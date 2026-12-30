//! The whole app on the real camera, as another app would see it. Never part of the default run:
//!   cargo test -p service --test real -- --ignored --nocapture
//! Close the app first. The first run fails with "no picture" until Windows' firewall has been told to allow the test program.
//! Then run it again. It uses its own shared memory, settings and folder, and puts the camera's settings back.
#![cfg(windows)]
use camera::{discover, id};
use service::{start, Config, Look, Mode, Output, Snapshot, View};
use std::time::{Duration, Instant};
use vcam::share::Reader;

const W: usize = 1920;
const H: usize = 1080;
const SEC: Duration = Duration::from_secs(20);

async fn picture(r: &Reader) -> Vec<u8> {
    let (mut b, end) = (vec![0u8; W * H * 3 / 2], Instant::now() + SEC);
    while Instant::now() < end {
        r.alive();
        if r.wait(0) && unsafe { r.copy_to(b.as_mut_ptr(), W, W, H) } { return b; }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("no picture");
}
/// Lets some pictures pass, so that a change has arrived and the glide to a new position has ended.
async fn later(r: &Reader) -> Vec<u8> { for _ in 0..50 { picture(r).await; } picture(r).await }
/// Average brightness in a grid of 32 by 18.
fn grid(b: &[u8]) -> Vec<i32> {
    (0..18 * 32).map(|i| { let (x, y) = (i % 32 * 60, i / 32 * 60); (0..60).flat_map(|v| b[(y + v) * W + x..][..60].iter()).map(|p| *p as i32).sum::<i32>() / 3600 }).collect()
}
fn apart(a: &[i32], b: &[i32]) -> i32 { a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<i32>() }
fn colorful(b: &[u8]) -> u32 { b[W * H..].iter().map(|v| v.abs_diff(128) as u32).max().unwrap() }

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the real camera"]
async fn webcam_colors_position_freeze_and_recording() {
    let (cam, _) = discover().await.expect("plug the camera in and turn it on");
    let before = cam.state().await.unwrap();
    let (lens, hz) = (before.setting(id::WEBCAM_LENS), before.setting(id::ANTI_FLICKER));
    let dir = tempfile::tempdir().unwrap();
    let name = format!("Local\\GoCamReal-{}", std::process::id());
    let run = start(Config { output: Output::Share(name.clone()), save_dir: dir.path().into(), ..Default::default() }, 0).await.unwrap();
    let e = &run.engine;
    let until = |what: &'static str, ok: fn(&Snapshot) -> bool| async move {
        let mut rx = e.watch();
        if tokio::time::timeout(SEC, rx.wait_for(|s| ok(s))).await.is_err() { panic!("never happened: {what}"); }
    };
    until("ready", |s| s.connected && s.output == "ready").await;
    // Everything below may fail. The camera gets its settings back all the same.
    let work = async {
        let r = Reader::create(&name).unwrap();
        for (lens, res) in [(4, 12), (0, 12), (3, 12), (4, 7), (2, 12)] {
            e.set_webcam(Some(lens), Some(res), None).await.unwrap();
            while r.wait(0) {}
            later(&r).await;
            println!("ok: lens {lens}, size {res}");
        }
        // Light flicker: 60 Hz gives 30 pictures a second, 50 Hz gives 25.
        for (hz, want) in [(2, 29.97), (3, 25.0)] {
            e.set_webcam(None, None, Some(hz)).await.unwrap();
            while r.wait(0) {}
            later(&r).await;
            let t = Instant::now();
            for _ in 0..75 { picture(&r).await; }
            let fps = 75. / t.elapsed().as_secs_f32();
            println!("flicker {hz}: {fps:.1} pictures a second");
            assert!((fps - want).abs() < 1.5);
        }

        let plain = later(&r).await;
        e.set_look(Look { filter: "grayscale".into(), ..Default::default() }).unwrap();
        let grey = later(&r).await;
        println!("color {} -> {}", colorful(&plain), colorful(&grey));
        assert!(colorful(&plain) > 8 && colorful(&grey) <= 2, "grayscale reached other apps");
        e.set_look(Default::default()).unwrap();
        assert!(colorful(&later(&r).await) > 8, "the colors came back");

        let straight = grid(&later(&r).await);
        let flipped = |g: &[i32]| -> Vec<i32> { g.chunks(32).flat_map(|l| l.iter().rev().copied()).collect() };
        println!("the scene itself moves by {}", apart(&straight, &grid(&later(&r).await)));
        e.set_view(View { mirror: true, ..Default::default() });
        let mirrored = grid(&later(&r).await);
        println!("mirror: {} against {}", apart(&mirrored, &flipped(&straight)), apart(&mirrored, &straight));
        assert!(apart(&mirrored, &flipped(&straight)) * 2 < apart(&mirrored, &straight), "mirrored");
        e.set_view(View { turn: 2, ..Default::default() });
        let upside: Vec<i32> = straight.iter().rev().copied().collect();
        let turned = grid(&later(&r).await);
        println!("half turn: {} against {}", apart(&turned, &upside), apart(&turned, &straight));
        assert!(apart(&turned, &upside) * 2 < apart(&turned, &straight), "turned");
        e.set_view(Default::default());
        later(&r).await;

        e.freeze(true);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let still = picture(&r).await;
        for _ in 0..20 { r.alive(); tokio::time::sleep(Duration::from_millis(100)).await; }
        assert!(picture(&r).await == still, "stands still");
        e.freeze(false);
        assert!(later(&r).await != still, "goes on");
        println!("ok: freeze");

        let view = e.frames.subscribe();
        e.set_mode(Mode::Computer).await.unwrap();
        until("live", |s| s.preview_live).await;
        e.record().await.unwrap();
        until("5 seconds", |s| s.record_seconds >= 5).await;
        e.stop().await.unwrap();
        drop(view);
        let copy = e.snapshot().copy;
        assert!(copy.as_ref().is_some_and(|c| c.done && c.name.ends_with(".mp4")), "{copy:?}");
        let f = std::fs::read_dir(dir.path()).unwrap().map(|f| f.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "mp4")).unwrap();
        // Decodes all of it, so damage would be reported.
        let p = std::process::Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(&f).args(["-f", "null", "-"]).output().unwrap();
        assert!(p.status.success() && p.stderr.is_empty(), "{}", String::from_utf8_lossy(&p.stderr));
        let p = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_name,width,height,start_time,duration", "-of", "compact"]).arg(&f).output().unwrap();
        let about = String::from_utf8_lossy(&p.stdout).into_owned();
        println!("recording: {about}");
        assert!(about.contains("h264") && about.contains("aac"));
        e.set_mode(Mode::Webcam).await.unwrap();
    };
    let failed = {
        use futures_util::FutureExt;
        std::panic::AssertUnwindSafe(work).catch_unwind().await
    };
    let back = e.set_webcam(lens, Some(12), hz).await;
    e.shutdown().await;
    // The camera needs a moment to report them.
    let mut after = cam.wait_ready(SEC).await.unwrap();
    for _ in 0..10 { if after.settings == before.settings { break; } tokio::time::sleep(Duration::from_secs(1)).await; after = cam.state().await.unwrap(); }
    println!("camera settings the same: {}", after.settings == before.settings);
    if let Err(p) = failed { std::panic::resume_unwind(p); }
    back.unwrap();
    assert_eq!(after.settings, before.settings, "every setting is as it was");
}
