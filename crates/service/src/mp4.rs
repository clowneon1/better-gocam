//! Moves the camera's picture and sound from .ts into .mp4 without changing them, so people do not need FFmpeg.
//! Anything unexpected is an error, never a guess: the caller then keeps the .ts.

use crate::ts::Demux;
use std::{fs::File, io::{BufWriter, Error, Read, Result, Seek, SeekFrom, Write}, path::Path};

const CLOCK: i64 = 90_000;
fn bad<T>(why: &str) -> Result<T> { Err(Error::other(why)) }

/// Writes `mp4`, which must not exist yet.
pub fn repack(ts: &Path, mp4: &Path) -> Result<()> {
    let mut from = File::open(ts)?;
    let mut w = Out { f: BufWriter::with_capacity(1 << 20, File::create_new(mp4)?), at: 0, last: None };
    w.put(&atom(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41"))?;
    let mdat = w.at;
    // The size is filled in at the end. The long form, because recordings can pass 4 GB.
    w.put(&[&[0, 0, 0, 1][..], b"mdat", &[0; 8]].concat())?;

    let (mut pictures, mut sounds, mut video, mut sound) = (Demux::default(), Demux::sound(), Video::default(), Sound::default());
    let mut b = vec![0; 188 * 2048];
    loop {
        let n = from.read(&mut b)?;
        if n == 0 { break; }
        for f in pictures.push(&b[..n]) { video.add(&f.data, f.pts, f.dts, &mut w)?; }
        for f in sounds.push(&b[..n]) { sound.add(&f.data, f.pts, video.track.start, &mut w)?; }
    }
    let Some(start) = video.track.start else { return bad("no picture") };
    sound.flush(start, &mut w)?;
    let size = w.at - mdat;
    let moov = moov(&video, &sound)?;
    w.put(&moov)?;
    w.f.seek(SeekFrom::Start(mdat + 8))?;
    w.f.write_all(&size.to_be_bytes())?;
    w.f.flush()?;
    w.f.get_ref().sync_all()
}

struct Out { f: BufWriter<File>, at: u64, last: Option<u32> }
impl Out {
    fn put(&mut self, b: &[u8]) -> Result<()> { self.at += b.len() as u64; self.f.write_all(b) }
    /// Adds one picture or piece of sound. Neighbours of the same kind share a chunk.
    fn sample(&mut self, t: &mut Track, b: &[u8]) -> Result<()> {
        if self.last.replace(t.id) == Some(t.id) { t.chunks.last_mut().unwrap().1 += 1; } else { t.chunks.push((self.at, 1)); }
        t.sizes.push(b.len() as u32);
        self.put(b)
    }
}

#[derive(Default)]
struct Track {
    id: u32,
    /// Time of the first sample, in the stream's clock.
    start: Option<i64>,
    sizes: Vec<u32>,
    /// How long each sample lasts, in the track's own clock.
    lasts: Vec<u32>,
    /// Where each chunk begins, and how many samples it has.
    chunks: Vec<(u64, u32)>,
}
/// The stream's clock starts over after 26 hours. Gives the time nearest to `to`.
fn unroll(t: i64, to: i64) -> i64 { to + (t - to + (1 << 32)).rem_euclid(1 << 33) - (1 << 32) }

#[derive(Default)]
struct Video { track: Track, now: i64, late: Vec<u32>, keys: Vec<u32>, sps: Vec<u8>, pps: Vec<u8> }
impl Video {
    fn add(&mut self, data: &[u8], pts: i64, dts: i64, w: &mut Out) -> Result<()> {
        self.track.id = 1;
        let (mut b, mut key) = (Vec::with_capacity(data.len() + 16), false);
        for n in units(data) {
            match n[0] & 31 {
                // Stored once for the whole file, so they must stay the same.
                k @ (7 | 8) => {
                    let kept = if k == 7 { &mut self.sps } else { &mut self.pps };
                    if kept.is_empty() { *kept = n.to_vec(); } else if kept != n { return bad("the picture's format changed"); }
                }
                9 => {} // only a mark between pictures
                k => { key |= k == 5; b.extend((n.len() as u32).to_be_bytes()); b.extend(n); }
            }
        }
        if b.is_empty() { return Ok(()); }
        if self.track.start.is_none() { self.track.start = Some(dts); self.now = dts; } else {
            let now = unroll(dts, self.now);
            if now <= self.now { return bad("the pictures are out of order"); }
            self.track.lasts.push((now - self.now).try_into().map_err(Error::other)?);
            self.now = now;
        }
        self.late.push((unroll(pts, dts) - dts).try_into().map_err(Error::other)?);
        if key { self.keys.push(self.late.len() as u32); }
        w.sample(&mut self.track, &b)
    }
}
/// The parts of a picture, which are separated by 0 0 1.
fn units(d: &[u8]) -> Vec<&[u8]> {
    let starts: Vec<usize> = d.windows(3).enumerate().filter(|(_, w)| *w == [0, 0, 1]).map(|(i, _)| i + 3).collect();
    starts.iter().enumerate().filter_map(|(i, &s)| {
        let part = &d[s..starts.get(i + 1).map_or(d.len(), |n| n - 3)];
        let end = part.iter().rposition(|b| *b != 0)? + 1; // a part never ends in zeros, they belong to the next mark
        Some(&part[..end])
    }).collect()
}

/// AAC pieces of 1024 samples each.
#[derive(Default)]
struct Sound { track: Track, format: Option<[u8; 2]>, rate: i64, now: i64, rest: Vec<u8>, early: Vec<(Vec<u8>, i64)> }
impl Sound {
    fn add(&mut self, data: &[u8], pts: i64, picture: Option<i64>, w: &mut Out) -> Result<()> {
        // The file starts with a picture. Until the first one is known, sound has to wait.
        self.early.push((data.to_vec(), pts));
        match picture { Some(p) => self.flush(p, w), None => Ok(()) }
    }
    fn flush(&mut self, picture: i64, w: &mut Out) -> Result<()> {
        for (data, pts) in std::mem::take(&mut self.early) { self.pieces(&data, pts, picture, w)?; }
        Ok(())
    }
    fn pieces(&mut self, data: &[u8], pts: i64, picture: i64, w: &mut Out) -> Result<()> {
        self.track.id = 2;
        // The time belongs to the first piece that begins in this data, not to the end of an older one. Others follow it.
        let (old, mut time, mut at) = (self.rest.len(), unroll(pts, picture), 0);
        let mut b = std::mem::take(&mut self.rest);
        b.extend_from_slice(data);
        while b.len() - at >= 7 {
            let h = &b[at..];
            let (long, len) = (if h[1] & 1 == 1 { 7 } else { 9 }, (h[3] as usize & 3) << 11 | (h[4] as usize) << 3 | h[5] as usize >> 5);
            let (rate, channels) = (h[2] >> 2 & 15, (h[2] & 1) << 2 | h[3] >> 6);
            let mark = |b: &[u8]| b[0] == 0xFF && b[1] & 0xF6 == 0xF0;
            if !mark(h) || len <= long || rate > 12 || (h.len() > len + 1 && !mark(&h[len..])) { at += 1; continue; }
            if h.len() < len { break; }
            if h[6] & 3 != 0 || channels == 0 { return bad("unknown kind of sound"); }
            let kind = (h[2] >> 6) + 1;
            let format = [kind << 3 | rate >> 1, rate << 7 | channels << 3];
            if *self.format.get_or_insert(format) != format { return bad("the sound's format changed"); }
            self.rate = [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350][rate as usize];
            let stamp = (at >= old).then_some(time);
            if stamp.is_some() { time += 1024 * CLOCK / self.rate; }
            self.piece(&h[long..len], stamp, picture, w)?;
            at += len;
        }
        self.rest = b.split_off(at);
        Ok(())
    }
    fn piece(&mut self, b: &[u8], stamp: Option<i64>, picture: i64, w: &mut Out) -> Result<()> {
        let Some(start) = self.track.start else {
            let Some(t) = stamp.filter(|t| *t >= picture) else { return Ok(()) }; // from before the first picture
            self.track.start = Some(t);
            self.now = 1024;
            self.track.lasts.push(1024);
            return w.sample(&mut self.track, b);
        };
        // Lost packets leave a gap. Hold the piece before it for longer, so sound and picture stay together.
        if let Some(t) = stamp {
            let off = (t - start) * self.rate / CLOCK - self.now;
            let last = self.track.lasts.last_mut().unwrap();
            if off.abs() > self.rate / 20 {
                let fixed = (*last as i64 + off).max(1);
                self.now += fixed - *last as i64;
                *last = fixed.try_into().map_err(Error::other)?;
            }
        }
        self.now += 1024;
        self.track.lasts.push(1024);
        w.sample(&mut self.track, b)
    }
}

fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> { [&(body.len() as u32 + 8).to_be_bytes()[..], name, body].concat() }
fn nums(n: impl IntoIterator<Item = u32>) -> Vec<u8> { n.into_iter().flat_map(u32::to_be_bytes).collect() }
/// Repeated values are stored once, with their count.
fn runs(v: impl IntoIterator<Item = u32>) -> Vec<u8> {
    let mut r: Vec<(u32, u32)> = vec![];
    for x in v { match r.last_mut() { Some((n, y)) if *y == x => *n += 1, _ => r.push((1, x)) } }
    [nums([0, r.len() as u32]), nums(r.into_iter().flat_map(|(n, x)| [n, x]))].concat()
}
const SQUARE: [u32; 9] = [1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30];

fn moov(v: &Video, s: &Sound) -> Result<Vec<u8>> {
    let Some((wide, high, deep)) = size(&v.sps) else { return bad("unknown picture format") };
    if v.pps.is_empty() { return bad("unknown picture format"); }
    let short = |n: usize| -> Result<[u8; 2]> { Ok(u16::try_from(n).map_err(Error::other)?.to_be_bytes()) };
    let mut avcc = [&[1, v.sps[1], v.sps[2], v.sps[3], 0xFF, 0xE1][..], &short(v.sps.len())?, &v.sps, &[1], &short(v.pps.len())?, &v.pps].concat();
    if let Some([chroma, light, color]) = deep { avcc.extend([0xFC | chroma, 0xF8 | light, 0xF8 | color, 0]); }
    let entry = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 16], &short(wide)?, &short(high)?, &nums([72 << 16, 72 << 16, 0]), &[0, 1], &[0; 32], &[0, 24, 0xFF, 0xFF], &atom(b"avcC", &avcc)].concat();

    let mut lasts = v.track.lasts.clone();
    lasts.push(lasts.last().copied().unwrap_or(3600)); // nothing says how long the last picture stays
    let first = v.late[0];
    let mut more = atom(b"stss", &[nums([0, v.keys.len() as u32]), nums(v.keys.iter().copied())].concat());
    if v.late.iter().any(|l| *l != 0) { more.extend(atom(b"ctts", &runs(v.late.iter().copied()))); }
    let video = Kind { handler: b"vide", head: atom(b"vmhd", &nums([1, 0, 0])), entry: atom(b"avc1", &entry), clock: CLOCK, size: [(wide as u32) << 16, (high as u32) << 16], volume: 0, skip: first, more };
    let (video, mut long) = trak(&v.track, &lasts, 0, video)?;
    let mut tracks = video;
    if let (Some(at), Some(format)) = (s.track.start, s.format) {
        let channels = match format[1] >> 3 & 15 { 7 => 8, n => n };
        // An "esds" box: descriptors inside descriptors, each with its length.
        let codec = [&[0x40, 0x15, 0, 0, 0][..], &[0; 8], &[5, 2], &format].concat();
        let esds = [&[0, 0, 0, 0, 3, (3 + 2 + codec.len() + 3) as u8, 0, 2, 0, 4, codec.len() as u8][..], &codec, &[6, 1, 2]].concat();
        let entry = [&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 8], &[0, channels, 0, 16, 0, 0, 0, 0], &nums([if s.rate < 1 << 16 { (s.rate as u32) << 16 } else { 0 }]), &atom(b"esds", &esds)].concat();
        let kind = Kind { handler: b"soun", head: atom(b"smhd", &[0; 8]), entry: atom(b"mp4a", &entry), clock: s.rate, size: [0, 0], volume: 0x100, skip: 0, more: vec![] };
        // The first picture is shown when it is due, which can be after it was sent.
        let (t, l) = trak(&s.track, &s.track.lasts, at - v.track.start.unwrap_or(at) - first as i64, kind)?;
        tracks.extend(t);
        long = long.max(l);
    }
    let head = [nums([0, 0, 0, 1000, long, 1 << 16]), vec![1, 0], vec![0; 10], nums(SQUARE), vec![0; 24], nums([3])].concat();
    Ok(atom(b"moov", &[atom(b"mvhd", &head), tracks].concat()))
}

struct Kind { handler: &'static [u8; 4], head: Vec<u8>, entry: Vec<u8>, clock: i64, size: [u32; 2], volume: u16, skip: u32, more: Vec<u8> }
/// One track that begins `wait` (in the stream's clock) after the film does. Also gives its end in milliseconds.
fn trak(t: &Track, lasts: &[u32], wait: i64, k: Kind) -> Result<(Vec<u8>, u32)> {
    let long: i64 = lasts.iter().map(|x| *x as i64).sum();
    let ms = |n: i64, clock: i64| u32::try_from(n * 1000 / clock).map_err(Error::other);
    // Sound that begins a moment before the first shown picture loses that moment.
    let (pause, cut) = (ms(wait.max(0), CLOCK)?, k.skip + ((-wait).max(0) * k.clock / CLOCK) as u32);
    let plays = ms((long - cut as i64 + k.skip as i64).max(0), k.clock)?;
    let mut edits = vec![];
    if pause > 0 { edits.extend([pause, u32::MAX, 1 << 16]); }
    edits.extend([plays, cut, 1 << 16]);
    let edits = atom(b"edts", &atom(b"elst", &nums([0, edits.len() as u32 / 3].into_iter().chain(edits))));
    let tkhd = [nums([3, 0, 0, t.id, 0, pause + plays, 0, 0, 0]), k.volume.to_be_bytes().to_vec(), vec![0; 2], nums(SQUARE), nums(k.size)].concat();
    let mdhd = [vec![1, 0, 0, 0], vec![0; 16], nums([k.clock as u32]), long.to_be_bytes().to_vec(), vec![0x55, 0xC4, 0, 0]].concat();
    let hdlr = [&[0; 8][..], k.handler, &[0; 12], b"Better GoCam\0"].concat();
    let dinf = atom(b"dinf", &atom(b"dref", &[nums([0, 1]), atom(b"url ", &[0, 0, 0, 1])].concat()));
    // Chunk number, samples in it, format 1: only where the number of samples changes.
    let mut chunks: Vec<[u32; 3]> = vec![];
    for (i, c) in t.chunks.iter().enumerate() { if chunks.last().is_none_or(|l| l[1] != c.1) { chunks.push([i as u32 + 1, c.1, 1]); } }
    let stbl = [
        atom(b"stsd", &[nums([0, 1]), k.entry].concat()),
        atom(b"stts", &runs(lasts.iter().copied())),
        k.more,
        atom(b"stsc", &[nums([0, chunks.len() as u32]), nums(chunks.into_iter().flatten())].concat()),
        atom(b"stsz", &[nums([0, 0, t.sizes.len() as u32]), nums(t.sizes.iter().copied())].concat()),
        atom(b"co64", &[nums([0, t.chunks.len() as u32]), t.chunks.iter().flat_map(|c| c.0.to_be_bytes()).collect()].concat()),
    ].concat();
    let minf = atom(b"minf", &[k.head, dinf, atom(b"stbl", &stbl)].concat());
    let mdia = atom(b"mdia", &[atom(b"mdhd", &mdhd), atom(b"hdlr", &hdlr), minf].concat());
    Ok((atom(b"trak", &[atom(b"tkhd", &tkhd), edits, mdia].concat()), pause + plays))
}

struct Bits<'a> { d: &'a [u8], at: usize }
impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> { let b = self.d.get(self.at / 8)? >> (7 - self.at % 8) & 1; self.at += 1; Some(b as u32) }
    fn bits(&mut self, n: u32) -> Option<u32> { (0..n).try_fold(0, |v, _| Some(v << 1 | self.bit()?)) }
    /// A number whose length is given by the zeros before it.
    fn num(&mut self) -> Option<u32> { let mut n = 0; while self.bit()? == 0 { n += 1; if n > 31 { return None; } } Some((1u32 << n) - 1 + self.bits(n)?) }
}
/// Width, height and, for the better profiles, the kind of color, out of an H.264 sequence header.
#[allow(clippy::type_complexity)]
fn size(sps: &[u8]) -> Option<(usize, usize, Option<[u8; 3]>)> {
    // A 3 after two zeros only keeps the data from looking like a mark.
    let (mut d, mut zeros) = (vec![], 0);
    for &b in sps.get(4..)? { if zeros >= 2 && b == 3 { zeros = 0; continue; } zeros = if b == 0 { zeros + 1 } else { 0 }; d.push(b); }
    let mut b = Bits { d: &d, at: 0 };
    b.num()?;
    let (mut chroma, mut deep) = (1, None);
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&sps[1]) {
        chroma = b.num()?;
        if chroma == 3 && b.bit()? == 1 { return None; }
        let (light, color) = (b.num()?, b.num()?);
        if chroma > 3 || light > 6 || color > 6 { return None; }
        deep = Some([chroma as u8, light as u8, color as u8]);
        b.bit()?;
        if b.bit()? == 1 {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if b.bit()? == 0 { continue; }
                let (mut last, mut next) = (8i32, 8i32);
                for _ in 0..if i < 6 { 16 } else { 64 } {
                    if next != 0 { let n = b.num()? as i32; next = (last + if n & 1 == 1 { n / 2 + 1 } else { -(n / 2) }) & 255; }
                    if next != 0 { last = next; }
                }
            }
        }
    }
    b.num()?;
    match b.num()? {
        0 => { b.num()?; }
        1 => { b.bit()?; b.num()?; b.num()?; for _ in 0..b.num()?.min(255) { b.num()?; } }
        _ => {}
    }
    b.num()?;
    b.bit()?;
    let (wide, high, whole) = (b.num()? as usize + 1, b.num()? as usize + 1, b.bit()? as usize);
    if wide > 1024 || high > 1024 { return None; }
    if whole == 0 { b.bit()?; }
    b.bit()?;
    let mut cut = [0; 4];
    if b.bit()? == 1 { for c in &mut cut { *c = b.num()? as usize; } }
    let (x, y) = (if matches!(chroma, 1 | 2) { 2 } else { 1 }, if chroma == 1 { 2 } else { 1 } * (2 - whole));
    Some(((wide * 16).checked_sub((cut[0].checked_add(cut[1])?).checked_mul(x)?)?, (high * 16 * (2 - whole)).checked_sub((cut[2].checked_add(cut[3])?).checked_mul(y)?)?, deep))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// A short film like the camera's, made by FFmpeg.
    fn film(d: &Path, more: &[&str]) -> std::path::PathBuf {
        let f = d.join("a.ts");
        let o = Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=25:duration=3", "-f", "lavfi", "-i", "sine=frequency=330:sample_rate=48000:duration=3", "-c:a", "aac", "-ac", "2", "-c:v", "libx264", "-preset", "ultrafast", "-g", "12", "-pix_fmt", "yuvj420p"]).args(more).arg(&f).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        f
    }
    /// A fingerprint of every decoded picture. Complaints of the decoder count as failures.
    fn pictures(f: &Path) -> Vec<String> {
        let o = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(f).args(["-map", "0:v:0", "-fps_mode", "passthrough", "-f", "framemd5", "-"]).output().unwrap();
        assert!(o.status.success() && o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap().lines().filter(|l| !l.starts_with('#')).map(|l| l.rsplit(',').next().unwrap().trim().into()).collect()
    }
    fn probe(f: &Path) -> serde_json::Value {
        let o = Command::new("ffprobe").args(["-v", "error", "-show_streams", "-show_format", "-count_packets", "-of", "json"]).arg(f).output().unwrap();
        assert!(o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn secs(v: &serde_json::Value) -> f64 { v.as_str().unwrap().parse().unwrap() }

    #[test]
    fn keeps_every_picture_and_the_sound() {
        // Without and with pictures that are sent in another order than shown.
        for more in [&["-tune", "zerolatency"][..], &["-preset", "medium", "-bf", "2"]] {
            let d = tempfile::tempdir().unwrap();
            let (ts, mp4) = (film(d.path(), more), d.path().join("a.mp4"));
            repack(&ts, &mp4).unwrap();
            let (old, new) = (pictures(&ts), pictures(&mp4));
            // The last one is only complete when another packet follows it.
            assert!(new.len() >= 73 && old[..new.len()] == new[..], "{more:?}: {} of {}", new.len(), old.len());
            let p = probe(&mp4);
            let (v, a) = (&p["streams"][0], &p["streams"][1]);
            assert_eq!((v["codec_name"].as_str(), v["width"].as_i64(), v["height"].as_i64(), v["r_frame_rate"].as_str()), (Some("h264"), Some(1920), Some(1080), Some("25/1")));
            assert_eq!((a["codec_name"].as_str(), a["sample_rate"].as_str(), a["channels"].as_i64()), (Some("aac"), Some("48000"), Some(2)));
            assert!(secs(&a["nb_read_packets"]) > 130., "{a}");
            assert!((2.8..3.2).contains(&secs(&p["format"]["duration"])) && (secs(&a["start_time"]) - secs(&v["start_time"])).abs() < 0.05, "{p}");
            let o = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&mp4).args(["-map", "0:a:0", "-f", "null", "-"]).output().unwrap();
            assert!(o.status.success() && o.stderr.is_empty(), "sound: {}", String::from_utf8_lossy(&o.stderr));
        }
    }
    #[test]
    fn works_without_sound() {
        let d = tempfile::tempdir().unwrap();
        let (ts, mp4) = (film(d.path(), &["-an"]), d.path().join("a.mp4"));
        repack(&ts, &mp4).unwrap();
        assert_eq!(probe(&mp4)["streams"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn lost_packets_cost_a_moment_but_not_the_length_or_the_sync() {
        let d = tempfile::tempdir().unwrap();
        let (ts, mp4) = (film(d.path(), &["-tune", "zerolatency"]), d.path().join("a.mp4"));
        let all = std::fs::read(&ts).unwrap();
        // Half a second is missing in the middle, cut between packets.
        let (a, b) = (all.len() / 188 / 2 * 188, all.len() / 188 * 2 / 3 * 188);
        std::fs::write(&ts, [&all[..a], &all[b..]].concat()).unwrap();
        repack(&ts, &mp4).unwrap();
        let p = probe(&mp4);
        assert!(pictures(&mp4).len() < 70);
        for s in [0, 1] { assert!((2.7..3.2).contains(&secs(&p["streams"][s]["duration"])), "{p}"); }
    }
    #[test]
    fn a_strange_file_is_an_error_and_an_existing_one_is_never_replaced() {
        let d = tempfile::tempdir().unwrap();
        let (ts, mp4) = (d.path().join("a.ts"), d.path().join("a.mp4"));
        for x in [vec![], b"not a video".to_vec(), vec![0x47; 188 * 50]] {
            std::fs::write(&ts, x).unwrap();
            assert!(repack(&ts, &mp4).is_err());
            std::fs::remove_file(&mp4).unwrap();
        }
        std::fs::write(&mp4, "mine").unwrap();
        assert!(repack(&film(d.path(), &[]), &mp4).is_err());
        assert_eq!(std::fs::read(&mp4).unwrap(), b"mine");
    }
    #[test]
    fn a_change_of_format_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        let (one, two) = (std::fs::read(film(d.path(), &["-an"])).unwrap(), std::fs::read(film(d.path(), &["-an", "-s", "1280x720"])).unwrap());
        let ts = d.path().join("both.ts");
        std::fs::write(&ts, [one, two].concat()).unwrap();
        assert!(repack(&ts, &d.path().join("a.mp4")).is_err());
    }
    #[test]
    fn reads_sizes_and_survives_damaged_headers() {
        assert!(size(&[]).is_none() && size(&[0x67, 100, 0, 40]).is_none());
        for i in 0..5000u32 { let _ = size(&(0..40).map(|k| (i.wrapping_mul(2_654_435_761).rotate_left(k) >> 7) as u8).collect::<Vec<_>>()); }
    }
    #[test]
    fn the_clock_may_start_over() {
        let end = 1i64 << 33;
        assert_eq!((unroll(10, end - 5), unroll(end - 5, 10), unroll(500, 400)), (end + 10, -5, 500));
        assert_eq!(unroll(3, 2 * end + 1), 2 * end + 3);
    }
    #[test]
    fn parts_of_a_picture_lose_only_their_marks() {
        assert_eq!(units(&[0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x65, 1, 0, 0, 3, 7, 0, 0, 1, 0x41, 5]), [&[9u8, 16][..], &[0x65, 1, 0, 0, 3, 7], &[0x41, 5]]);
    }
}
