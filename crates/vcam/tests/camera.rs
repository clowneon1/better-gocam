//! Opens the camera the way Windows does, without installing it.
#![cfg(windows)]
use std::process::Command;
use vcam::{decode::{Decoder, Media}, share::{Picture, Writer}, source::{DllCanUnloadNow, DllGetClassObject, CLSID_CAMERA, TEST_SHARE}};
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::Com::*}};

unsafe fn open() -> (IMFActivate, IMFMediaSource) {
    let mut p = std::ptr::null_mut();
    DllGetClassObject(&CLSID_CAMERA, &IClassFactory::IID, &mut p).ok().unwrap();
    let a: IMFActivate = IClassFactory::from_raw(p).CreateInstance(None).unwrap();
    let s = a.ActivateObject().unwrap();
    (a, s)
}
unsafe fn next(r: &IMFSourceReader) -> (Vec<u8>, i64) {
    loop {
        let (mut flags, mut time, mut s) = (0, 0, None);
        r.ReadSample(0, 0, None, Some(&mut flags), Some(&mut time), Some(&mut s)).unwrap();
        if let Some(s) = s {
            let b = s.ConvertToContiguousBuffer().unwrap();
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n)).unwrap();
            let v = std::slice::from_raw_parts(p, n as usize).to_vec();
            b.Unlock().unwrap();
            return (v, time);
        }
    }
}

// One test, because the shared memory name is one setting for the whole program.
#[test]
fn an_app_can_open_the_camera_and_see_the_picture() {
    unsafe {
        let _media = Media::start().unwrap();
        let name = format!("Local\\GoCamTest-{}-source", std::process::id());
        *TEST_SHARE.write().unwrap() = Some(name.clone());
        let mut p = std::ptr::null_mut();
        assert_eq!(DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut p), CLASS_E_CLASSNOTAVAILABLE);
        for round in 0..2 {
            let (activate, source) = open();
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            let r = MFCreateSourceReaderFromMediaSource(&source, None).unwrap();
            assert!(Writer::open(&name).is_none(), "looking at the camera is not using it");
            let (w, h) = if round == 0 { (1920usize, 1080usize) } else { (1280, 720) };
            let t = r.GetNativeMediaType(0, round).unwrap();
            assert_eq!(t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), (w as u64) << 32 | h as u64);
            r.SetCurrentMediaType(0, None, &t).unwrap();
            let (grey, _) = next(&r);
            assert_eq!((grey.len(), grey[0]), (w * h * 3 / 2, 40), "plain grey until there is a picture");
            let out = Writer::open(&name).expect("the camera is in use");
            assert!(out.in_use());
            let (y, uv) = (vec![150; 1920 * 1080], vec![90; 1920 * 540]);
            let mut last = 0;
            let mut seen = false;
            for _ in 0..12 {
                assert!(out.put(&Picture { y: &y, uv: &uv, pitch: 1920, uv_pitch: 1920, w: 1920, h: 1080, full_range: false }));
                let (v, time) = next(&r);
                assert!(time > last);
                last = time;
                seen |= v[w * h / 2] == 150 && v[w * h + 9] == 90;
            }
            assert!(seen, "the picture arrives, resized when the app wants 720p");
            drop(r);
            let _ = source.Shutdown();
            assert!(source.GetCharacteristics().is_err());
            let _ = activate.ShutdownObject();
            drop((source, activate, out));
            assert!(Writer::open(&name).is_none(), "closing the app frees the camera");
        }
        assert_eq!(DllCanUnloadNow(), S_OK, "nothing is left behind");
    }
}

/// A short H.264 clip like the camera's, as separate frames.
fn clip() -> Vec<Vec<u8>> {
    let o = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "color=c=0xC04020:s=1920x1080:r=25:d=1", "-vf", "scale=out_range=pc:out_color_matrix=bt709,format=yuvj420p", "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-g", "13", "-x264-params", "slices=1:aud=1", "-color_range", "pc", "-f", "h264", "-"]).output().expect("ffmpeg");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    frames(&o.stdout)
}
fn frames(d: &[u8]) -> Vec<Vec<u8>> {
    let mut at: Vec<usize> = (0..d.len() - 5).filter(|&i| d[i..i + 4] == [0, 0, 0, 1] && d[i + 4] & 31 == 9).collect();
    at.push(d.len());
    at.windows(2).map(|w| d[w[0]..w[1]].to_vec()).collect()
}
fn decodes(gpu: bool) {
    let _media = Media::start().unwrap();
    let mut d = match Decoder::new(gpu) { Ok(d) => d, Err(e) if gpu => { eprintln!("no graphics decoder here: {e}"); return } Err(e) => panic!("{e}") };
    let frames = clip();
    let (mut n, mut worst_wait) = (0, 0);
    for (i, f) in frames.iter().enumerate() {
        d.push(f, i as i64 * 40_000, |p| {
            n += 1;
            assert_eq!((p.w, p.h, p.full_range), (1920, 1080, true));
            // 0xC04020 as full range BT.709 brightness.
            assert!((p.y[p.pitch * 500 + 900] as i32 - 88).abs() < 5, "{}", p.y[p.pitch * 500 + 900]);
            assert!(p.uv[p.pitch * 200 + 901] > 170, "red is high in the colour part");
        }).unwrap();
        worst_wait = worst_wait.max(i as i32 + 1 - n);
    }
    assert!(n >= 24, "{n} of {} pictures came out", frames.len());
    assert!(worst_wait <= 1, "pictures come out right away, not {worst_wait} later");
}
#[test]
fn decodes_on_the_processor() { decodes(false) }
#[test]
fn decodes_on_the_graphics_card() { decodes(true) }
#[test]
fn damaged_video_does_not_break_the_decoder() {
    let _media = Media::start().unwrap();
    let mut d = Decoder::new(false).unwrap();
    let (frames, mut n) = (clip(), 0);
    let _ = d.push(&[0, 0, 0, 1, 0x65, 1, 2, 3, 4, 5, 6, 7], 0, |_| {});
    let _ = d.push(&frames[0][..frames[0].len() / 2], 0, |_| {});
    for (i, f) in frames.iter().enumerate() { let _ = d.push(f, i as i64 * 40_000, |_| n += 1); }
    assert!(n >= 12, "{n}");
}

/// A detailed clip, decoded with a look. Gives the last picture, without gaps, and the time each took.
fn graded(gpu: bool, look: look::Look, view: look::View, size: usize, clip: &[Vec<u8>]) -> Option<(Vec<u8>, Vec<u8>, f64)> {
    let _media = Media::start().unwrap();
    let mut d = match Decoder::new(gpu) { Ok(d) => d, Err(_) if gpu => return None, Err(e) => panic!("{e}") };
    d.set_grade(Some(std::sync::Arc::new(look::Grade::new(look.table(size, None), look.sharp))));
    d.set_place(view.place());
    let (mut last, t) = ((vec![], vec![]), std::time::Instant::now());
    for (i, f) in clip.iter().enumerate() {
        d.push(f, i as i64 * 40_000, |p| {
            assert_eq!((p.w, p.h, p.full_range), (1920, 1080, false));
            let rows = |b: &[u8], pitch: usize| b.chunks(pitch).flat_map(|r| r[..p.w].to_vec()).collect::<Vec<u8>>();
            last = (rows(p.y, p.pitch), rows(p.uv, p.uv_pitch));
        }).unwrap();
    }
    Some((last.0, last.1, t.elapsed().as_secs_f64() * 1000. / clip.len() as f64))
}
#[test]
fn the_graphics_card_and_the_processor_give_the_same_picture() {
    let o = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=25:d=0.4", "-vf", "gblur=3,scale=out_range=pc:out_color_matrix=bt709,format=yuvj420p", "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-qp", "12", "-x264-params", "slices=1:aud=1", "-color_range", "pc", "-f", "h264", "-"]).output().expect("ffmpeg");
    let clip = frames(&o.stdout);
    let straight = look::View::default();
    let full = look::SIZE;
    for (look, view, size) in [
        (look::Look::default(), straight, full),
        (look::Look { exp: 0.2, con: 0.3, warm: -0.3, sat: 0.2, sharp: 0.6, w: [[-0.4, 0.2, 0.], [0.; 3], [0.3, 0., 0.1]], filter: "teal-orange".into(), mix: 0.7, ..Default::default() }, straight, full),
        (look::Look { filter: "mono".into(), ..Default::default() }, straight, full),
        (look::Look::default(), look::View { zoom: 1.8, x: 0.4, y: -0.3, tilt: 6., turn: 0, mirror: true }, full),
        (look::Look::default(), look::View { turn: 1, ..straight }, full),
        // Moved without a color change: the app then uses the smallest table there is.
        (look::Look::default(), look::View { mirror: true, ..straight }, 2),
    ] {
        let (cy, cuv, cpu) = graded(false, look.clone(), view, size, &clip).unwrap();
        let Some((gy, guv, gpu)) = graded(true, look, view, size, &clip) else { eprintln!("no graphics decoder here"); return };
        println!("each picture: processor {cpu:.1} ms, graphics card {gpu:.1} ms, waiting included");
        for (what, a, b) in [("brightness", &cy, &gy), ("color", &cuv, &guv)] {
            assert_eq!(a.len(), b.len());
            let off = |by: u8| a.iter().zip(b.iter()).filter(|(a, b)| a.abs_diff(**b) > by).count() as f64 / a.len() as f64;
            let mean = a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / a.len() as f64;
            assert!(mean < 1.1 && off(3) < 0.02 && off(6) < 0.01, "{what}: {mean:.2} off on average, {:.2}% clearly off", off(6) * 100.);
        }
    }
}
#[test]
fn names_the_graphics_card() {
    let n = vcam::decode::graphics_card();
    println!("graphics card: {n:?}");
    let _media = Media::start().unwrap();
    if Decoder::new(true).is_ok() { assert!(n.is_some_and(|n| n.len() > 2 && !n.contains('\0'))); }
}
