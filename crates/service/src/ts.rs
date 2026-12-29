//! Takes the H.264 pictures, or the sound, out of the camera's stream without touching their content.

use bytes::Bytes;

/// One complete compressed picture, or some sound.
#[derive(Debug, PartialEq)]
pub struct Frame {
    /// A picture that can be shown without the ones before it.
    pub key: bool,
    pub micros: i64,
    /// When to show it and when to decode it, in the stream's own clock (90 kHz).
    pub pts: i64,
    pub dts: i64,
    pub data: Bytes,
}

/// Reads MPEG-TS packets. After a lost packet it waits for the next key picture, so damage is never shown.
#[derive(Default)]
pub struct Demux { rest: Vec<u8>, pid: Option<u16>, count: Option<u8>, open: Option<Vec<u8>>, synced: bool, sound: bool }
impl Demux {
    /// Takes out the sound instead of the pictures.
    pub fn sound() -> Self { Self { sound: true, ..Default::default() } }
    pub fn push(&mut self, data: &[u8]) -> Vec<Frame> {
        let mut out = vec![];
        if self.rest.is_empty() && data.len() % 188 == 0 {
            // The usual case: whole packets.
            for p in data.chunks_exact(188) { self.packet(p, &mut out); }
            return out;
        }
        let mut all = std::mem::take(&mut self.rest);
        all.extend_from_slice(data);
        let mut at = 0;
        while all.len() - at >= 188 { if all[at] == 0x47 { self.packet(&all[at..at + 188], &mut out); at += 188; } else { at += 1; } }
        self.rest = all.split_off(at);
        out
    }

    fn packet(&mut self, p: &[u8], out: &mut Vec<Frame>) {
        if p[0] != 0x47 { return self.lost(); }
        let (start, pid) = (p[1] & 0x40 != 0, (p[1] as u16 & 31) << 8 | p[2] as u16);
        let (extra, has_data) = (p[3] & 0x20 != 0, p[3] & 0x10 != 0);
        let from = 4 + if extra { 1 + p[4] as usize } else { 0 };
        if !has_data || from >= 188 { return; }
        let d = &p[from..];
        if start && d.len() > 8 && d[..3] == [0, 0, 1] && (if self.sound { d[3] >> 5 == 6 } else { d[3] >> 4 == 0xE }) && self.pid.is_none() { self.pid = Some(pid); }
        if self.pid != Some(pid) { return; }
        let n = p[3] & 15;
        if self.count.replace(n).is_some_and(|c| (c + 1) & 15 != n) { self.lost(); }
        if start { self.close(out); self.open = Some(vec![]); }
        let Some(o) = &mut self.open else { return };
        o.extend_from_slice(d);
        if o.len() > 8_000_000 { return self.lost(); }
        // Only the last packet of a picture is padded. Seeing that saves waiting for the next picture.
        let padded = extra && (p[4] == 0 || p[5] == 0);
        if padded && !start { self.close(out); }
    }
    fn lost(&mut self) { self.open = None; self.synced = false; }

    fn close(&mut self, out: &mut Vec<Frame>) {
        let Some(p) = self.open.take() else { return };
        if p.len() < 14 || p[..3] != [0, 0, 1] || p[7] & 0x80 == 0 { return; }
        let Some(data) = p.get(9 + p[8] as usize..).filter(|d| !d.is_empty()) else { return };
        let t = |i: usize| p[i] as i64;
        let time = |i: usize| (t(i) >> 1 & 7) << 30 | t(i + 1) << 22 | (t(i + 2) >> 1) << 15 | t(i + 3) << 7 | t(i + 4) >> 1;
        let pts = time(9);
        let dts = if p[7] & 0x40 != 0 && p.len() > 18 { time(14) } else { pts };
        let key = self.sound || is_key(data);
        self.synced |= key;
        if self.synced { out.push(Frame { key, micros: pts * 100 / 9, pts, dts, data: Bytes::copy_from_slice(data) }); }
    }
}
/// Looks for the first picture part, which comes after a few short headers.
fn is_key(d: &[u8]) -> bool {
    d.windows(4).filter(|w| w[..3] == [0, 0, 1]).map(|w| w[3] & 31).find(|k| matches!(k, 1 | 5)) == Some(5)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Wraps a picture the way the camera does.
    fn ts(kind: u8, len: usize, time: i64, count: &mut u8) -> Vec<u8> {
        let mut pes = vec![0, 0, 1, 0xE0, 0, 0, 0x80, 0x80, 5, 0x21 | (time >> 29 & 14) as u8, (time >> 22) as u8, (time >> 14) as u8 | 1, (time >> 7) as u8, (time << 1) as u8 | 1, 0, 0, 0, 1, 9, 16, 0, 0, 0, 1, kind];
        pes.resize(pes.len() + len, 7);
        let (mut out, mut first) = (vec![], true);
        for c in pes.chunks(184) {
            let pad = 184 - c.len();
            out.extend([0x47, if first { 0x50 } else { 0x10 }, 0x11, (if pad > 0 { 0x30 } else { 0x10 }) | *count]);
            if pad > 0 { out.push(pad as u8 - 1); if pad > 1 { out.push(0); out.resize(out.len() + pad - 2, 0xFF); } }
            out.extend(c);
            *count = (*count + 1) & 15;
            first = false;
        }
        out
    }
    const KEY: u8 = 0x65;
    const NEXT: u8 = 0x41;
    fn feed(d: &mut Demux, b: &[u8]) -> Vec<(bool, i64, usize)> { d.push(b).into_iter().map(|f| (f.key, f.micros, f.data.len())).collect() }

    #[test]
    fn finds_every_picture_however_the_bytes_arrive() {
        let mut n = 0;
        // 159 + 25 bytes fill a packet exactly, so nothing marks the end until the next picture starts.
        let s = [ts(KEY, 3000, 90_000, &mut n), ts(NEXT, 159 + 184, 93_600, &mut n), ts(NEXT, 400, 97_200, &mut n)].concat();
        for size in [1, 100, 188, 564, 1316, 9000] {
            let mut d = Demux::default();
            let got: Vec<_> = s.chunks(size).flat_map(|c| feed(&mut d, c)).collect();
            assert_eq!(got, [(true, 1_000_000, 3011), (false, 1_040_000, 354), (false, 1_080_000, 411)], "chunk size {size}");
        }
    }
    #[test]
    fn a_picture_is_ready_with_its_last_packet() {
        assert_eq!(feed(&mut Demux::default(), &ts(KEY, 3000, 0, &mut 0)).len(), 1);
    }
    #[test]
    fn waits_for_a_key_picture_at_the_start_and_after_a_loss() {
        let (mut d, mut n) = (Demux::default(), 0);
        assert!(feed(&mut d, &ts(NEXT, 900, 0, &mut n)).is_empty());
        assert_eq!(feed(&mut d, &ts(KEY, 900, 0, &mut n)).len(), 1);
        let broken = ts(NEXT, 900, 0, &mut n);
        assert!(feed(&mut d, &[&broken[..188], &broken[376..]].concat()).is_empty());
        assert!(feed(&mut d, &ts(NEXT, 900, 0, &mut n)).is_empty());
        assert_eq!(feed(&mut d, &ts(KEY, 900, 0, &mut n)).len(), 1);
    }
    #[test]
    fn survives_nonsense() {
        let mut d = Demux::default();
        for i in 0..200usize { d.push(&vec![(i * 37) as u8; i * 7]); d.push(&[0x47; 188]); d.push(&[&[0x47, 0x40, 0x11, 0x30, 255][..], &[0; 183]].concat()); }
        let mut n = 0;
        d = Demux::default();
        assert_eq!(feed(&mut d, &ts(KEY, 10, 0, &mut n)).len() , 0, "a one packet picture waits for the next");
        assert_eq!(feed(&mut d, &ts(KEY, 900, 0, &mut n)).len(), 2);
    }
}
