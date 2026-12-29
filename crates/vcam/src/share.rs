//! The memory that carries pictures from the app to the camera service.
//!
//! The service side creates it, because only services may create names every session can see.
//! Its presence, and how recently it was read, tells the app whether any app is using the camera.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use windows::{core::*, Win32::{Foundation::*, Security::{Authorization::*, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES}, System::{Memory::*, SystemInformation::GetTickCount64, Threading::*}}};

pub const MAX_W: usize = 1920;
pub const MAX_H: usize = 1080;
const SLOT: usize = MAX_W * MAX_H * 3 / 2;
const DATA: usize = 4096;
const SIZE: usize = DATA + 3 * SLOT;
const MAGIC: u32 = 0x4743_0001;
/// Without a request for this long, nobody is using the camera any more.
const IDLE_MS: u64 = 2000;
/// Without a new picture for this long, the last one is not worth showing any more.
const STALE_MS: u64 = 5000;

#[repr(C)]
struct Slot { seq: AtomicU32, w: AtomicU32, h: AtomicU32 }
#[repr(C)]
struct Head { magic: AtomicU32, latest: AtomicU32, read_ms: AtomicU64, write_ms: AtomicU64, slots: [Slot; 3] }

struct Map { section: HANDLE, event: HANDLE, view: *mut u8 }
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Map {
    unsafe fn new(section: HANDLE, event: HANDLE) -> Result<Self> {
        let v = MapViewOfFile(section, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, SIZE);
        let m = Self { section, event, view: v.Value as *mut u8 };
        if m.view.is_null() { Err(Error::from_thread()) } else { Ok(m) }
    }
    fn head(&self) -> &Head { unsafe { &*(self.view as *const Head) } }
    fn slot(&self, n: u32) -> (&Slot, *mut u8) { let i = n as usize % 3; (&self.head().slots[i], unsafe { self.view.add(DATA + i * SLOT) }) }
}
impl Drop for Map {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() { let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view as _ }); }
            let _ = CloseHandle(self.section);
            let _ = CloseHandle(self.event);
        }
    }
}
fn now() -> u64 { unsafe { GetTickCount64() } }
fn event_name(n: &str) -> HSTRING { HSTRING::from(format!("{n}-new")) }

/// The camera side: takes pictures out.
pub struct Reader(Map);
impl Reader {
    pub fn create(name: &str) -> Result<Self> {
        unsafe {
            // Windows, the camera service and the signed-in user. Nobody else, and nothing over the network.
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;GA;;;OW)(A;;GRGW;;;IU)S:(ML;;NW;;;ME)"), SDDL_REVISION_1, &mut sd, None)?;
            let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
            let made = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, SIZE as u32, &HSTRING::from(name));
            let event = CreateEventW(Some(&sa), false, false, &event_name(name));
            let _ = LocalFree(Some(HLOCAL(sd.0)));
            let section = made?;
            let event = event.inspect_err(|_| { let _ = CloseHandle(section); })?;
            let m = Map::new(section, event)?;
            m.head().read_ms.store(now(), Relaxed);
            m.head().magic.store(MAGIC, Release);
            Ok(Self(m))
        }
    }
    /// Says that an app is using the camera.
    pub fn alive(&self) { self.0.head().read_ms.store(now(), Relaxed); }
    /// Waits for a picture newer than the last wait, for at most `ms`.
    pub fn wait(&self, ms: u32) -> bool { unsafe { WaitForSingleObject(self.0.event, ms) == WAIT_OBJECT_0 } }

    /// Copies the newest picture into an NV12 buffer, resized if needed. False when there is none.
    ///
    /// # Safety
    /// `to` must hold `pitch * h * 3 / 2` bytes.
    pub unsafe fn copy_to(&self, to: *mut u8, pitch: usize, w: usize, h: usize) -> bool {
        let head = self.0.head();
        for _ in 0..4 {
            let n = head.latest.load(Acquire);
            if n == 0 || now().saturating_sub(head.write_ms.load(Relaxed)) > STALE_MS { return false; }
            let (s, data) = self.0.slot(n);
            let (sw, sh) = (s.w.load(Relaxed) as usize, s.h.load(Relaxed) as usize);
            // The other side is a normal program, so check what it says before using it.
            if s.seq.load(Acquire) != n || !usable(sw, sh) { continue; }
            if (sw, sh) == (w, h) {
                for y in 0..h * 3 / 2 { std::ptr::copy_nonoverlapping(data.add(y * w), to.add(y * pitch), w); }
            } else {
                resize(data, sw, sh, to, pitch, w, h);
            }
            std::sync::atomic::fence(Acquire);
            if s.seq.load(Relaxed) == n { return true; }
        }
        false
    }
}
fn usable(w: usize, h: usize) -> bool { w >= 16 && h >= 16 && w <= MAX_W && h <= MAX_H && w % 2 == 0 && h % 2 == 0 }

/// Smooth resize of NV12, for when the camera sends 720p and the app wants 1080p, or the other way round.
unsafe fn resize(from: *const u8, sw: usize, sh: usize, to: *mut u8, pitch: usize, w: usize, h: usize) {
    plane::<1>(from, (sw, sh), sw, to, (w, h), pitch);
    plane::<2>(from.add(sw * sh), (sw / 2, sh / 2), sw, to.add(pitch * h), (w / 2, h / 2), pitch);
}
/// Which two neighbours to mix, and how much of the second (0 to 128).
fn mix(from: usize, to: usize) -> Vec<(usize, usize, u16)> {
    (0..to).map(|i| { let p = ((i * 2 + 1) * from * 128 / to).saturating_sub(128); let a = (p >> 8).min(from - 1); (a, (a + 1).min(from - 1), (p & 255) as u16 / 2) }).collect()
}
/// Widens each source row once, then mixes whole rows, which the processor does many pixels at a time.
unsafe fn plane<const N: usize>(f: *const u8, (sw, sh): (usize, usize), row: usize, t: *mut u8, (w, h): (usize, usize), pitch: usize) {
    let xs = mix(sw, w);
    let mut rows = [(usize::MAX, vec![0u8; w * N]), (usize::MAX, vec![0u8; w * N])];
    for (y, (y0, y1, fy)) in mix(sh, h).into_iter().enumerate() {
        for y in [y0, y1] {
            let r = &mut rows[y & 1];
            if r.0 == y { continue; }
            r.0 = y;
            let line = std::slice::from_raw_parts(f.add(y * row), sw * N);
            for (o, &(a, b, fx)) in r.1.chunks_exact_mut(N).zip(&xs) {
                for c in 0..N { o[c] = ((line[a * N + c] as u16 * (128 - fx) + line[b * N + c] as u16 * fx + 64) >> 7) as u8; }
            }
        }
        let out = std::slice::from_raw_parts_mut(t.add(y * pitch), w * N);
        for ((o, a), b) in out.iter_mut().zip(&rows[y0 & 1].1).zip(&rows[y1 & 1].1) { *o = ((*a as u16 * (128 - fy) + *b as u16 * fy + 64) >> 7) as u8; }
    }
}

/// One decoded NV12 picture, still in the decoder's memory.
pub struct Picture<'a> { pub y: &'a [u8], pub uv: &'a [u8], pub pitch: usize, pub uv_pitch: usize, pub w: usize, pub h: usize, pub full_range: bool }

/// The app side: puts pictures in.
pub struct Writer(Map);
impl Writer {
    /// None while no app has the camera open.
    pub fn open(name: &str) -> Option<Self> {
        unsafe {
            let section = OpenFileMappingW((FILE_MAP_READ | FILE_MAP_WRITE).0, false, &HSTRING::from(name)).ok()?;
            let event = OpenEventW(EVENT_MODIFY_STATE, false, &event_name(name)).inspect_err(|_| { let _ = CloseHandle(section); }).ok()?;
            let m = Map::new(section, event).ok()?;
            (m.head().magic.load(Acquire) == MAGIC).then_some(Self(m))
        }
    }
    pub fn in_use(&self) -> bool { now().saturating_sub(self.0.head().read_ms.load(Relaxed)) < IDLE_MS }

    /// Shows the last picture for longer, for a frozen picture.
    pub fn keep(&self) { self.0.head().write_ms.store(now(), Relaxed); unsafe { let _ = SetEvent(self.0.event); } }
    pub fn put(&self, p: &Picture) -> bool {
        if !usable(p.w, p.h) || p.pitch < p.w || p.uv_pitch < p.w || p.y.len() < p.pitch * (p.h - 1) + p.w || p.uv.len() < p.uv_pitch * (p.h / 2 - 1) + p.w { return false; }
        let head = self.0.head();
        let n = head.latest.load(Relaxed).wrapping_add(1).max(1);
        let (s, data) = self.0.slot(n);
        s.seq.store(0, Relaxed);
        std::sync::atomic::fence(Release);
        s.w.store(p.w as u32, Relaxed);
        s.h.store(p.h as u32, Relaxed);
        let out = unsafe { std::slice::from_raw_parts_mut(data, p.w * p.h * 3 / 2) };
        let (oy, ouv) = out.split_at_mut(p.w * p.h);
        for (o, i) in oy.chunks_exact_mut(p.w).zip(p.y.chunks(p.pitch)) { if p.full_range { luma(o, &i[..p.w]) } else { o.copy_from_slice(&i[..p.w]) } }
        for (o, i) in ouv.chunks_exact_mut(p.w).zip(p.uv.chunks(p.uv_pitch)) { if p.full_range { chroma(o, &i[..p.w]) } else { o.copy_from_slice(&i[..p.w]) } }
        s.seq.store(n, Release);
        head.latest.store(n, Release);
        head.write_ms.store(now(), Relaxed);
        unsafe { let _ = SetEvent(self.0.event); }
        true
    }
}
// GoPro sends brightness 0 to 255. Webcam apps expect 16 to 235, and would show it with crushed blacks.
fn luma(o: &mut [u8], i: &[u8]) { for (o, i) in o.iter_mut().zip(i) { *o = ((*i as u16 * 220 + 128) >> 8) as u8 + 16; } }
fn chroma(o: &mut [u8], i: &[u8]) { for (o, i) in o.iter_mut().zip(i) { *o = ((*i as u16 * 225 + 4096) >> 8) as u8; } }

#[cfg(test)]
mod tests {
    use super::*;
    fn name(n: &str) -> String { format!("Local\\GoCamTest-{}-{n}", std::process::id()) }
    fn grey(w: usize, h: usize, v: u8, full: bool) -> (Vec<u8>, Vec<u8>, bool) { (vec![v; w * h], vec![128; w * h / 2], full) }
    fn put(w: &Writer, (y, uv, full_range): &(Vec<u8>, Vec<u8>, bool), wd: usize, h: usize) -> bool { w.put(&Picture { y, uv, pitch: wd, uv_pitch: wd, w: wd, h, full_range: *full_range }) }
    fn get(r: &Reader, w: usize, h: usize) -> Option<Vec<u8>> { let mut b = vec![0; w * h * 3 / 2]; unsafe { r.copy_to(b.as_mut_ptr(), w, w, h) }.then_some(b) }

    #[test]
    fn carries_a_picture_across() {
        let n = name("carry");
        assert!(Writer::open(&n).is_none(), "nothing to write to until an app opens the camera");
        let r = Reader::create(&n).unwrap();
        let w = Writer::open(&n).unwrap();
        assert!(w.in_use() && get(&r, 1280, 720).is_none());
        assert!(put(&w, &grey(1280, 720, 90, false), 1280, 720));
        assert!(r.wait(100) && !r.wait(0), "each picture is announced once");
        let b = get(&r, 1280, 720).unwrap();
        assert!(b[..1280 * 720].iter().all(|v| *v == 90) && b[1280 * 720..].iter().all(|v| *v == 128));
    }
    #[test]
    fn full_range_becomes_the_range_webcam_apps_expect() {
        let mut o = [0; 3];
        luma(&mut o, &[0, 128, 255]);
        assert_eq!(o, [16, 126, 235]);
        chroma(&mut o, &[0, 128, 255]);
        assert_eq!(o, [16, 128, 240]);
    }
    #[test]
    fn resizes_for_apps_that_want_another_size() {
        let n = name("size");
        let (r, w) = (Reader::create(&n).unwrap(), None::<Writer>);
        let w = w.or(Writer::open(&n)).unwrap();
        let mut p = grey(64, 64, 40, false);
        for y in 0..64 { p.0[y * 64 + 32..(y + 1) * 64].fill(200); }
        assert!(put(&w, &p, 64, 64));
        let b = get(&r, 128, 32).unwrap();
        assert_eq!((b[5], b[127], b[128 * 32 + 7]), (40, 200, 128));
    }
    #[test]
    fn is_quick_enough_for_live_video() {
        let n = name("speed");
        let r = Reader::create(&n).unwrap();
        let w = Writer::open(&n).unwrap();
        let time = |what: &str, f: &dyn Fn()| { let t = std::time::Instant::now(); for _ in 0..20 { f(); } let ms = t.elapsed().as_secs_f64() * 50.0; println!("{what}: {ms:.2} ms"); ms };
        let (big, small) = (grey(1920, 1080, 90, true), grey(1280, 720, 90, true));
        let mut all = time("put 1080p", &|| assert!(put(&w, &big, 1920, 1080)));
        all += time("take 1080p", &|| assert!(get(&r, 1920, 1080).is_some()));
        assert!(put(&w, &small, 1280, 720));
        all += time("take 720p as 1080p", &|| assert!(get(&r, 1920, 1080).is_some()));
        assert!(all < 40.0, "{all} ms: one picture lasts 40 ms");
    }
    #[test]
    fn nonsense_sizes_are_ignored() {
        let n = name("bad");
        let r = Reader::create(&n).unwrap();
        let w = Writer::open(&n).unwrap();
        assert!(!put(&w, &grey(4000, 16, 1, false), 4000, 16));
        assert!(!w.put(&Picture { y: &[0; 10], uv: &[0; 10], pitch: 64, uv_pitch: 64, w: 64, h: 64, full_range: false }));
        assert!(put(&w, &grey(64, 64, 9, false), 64, 64));
        w.0.slot(1).0.w.store(60_000, Relaxed); // a hostile writer
        assert!(get(&r, 64, 64).is_none());
    }
}
