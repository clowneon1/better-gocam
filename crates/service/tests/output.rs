//! The picture as other apps get it, from the simulated camera through the real decoder.
#![cfg(windows)]
use service::{start, Config, Output, Running, Snapshot};
use sim::Sim;
use std::time::Duration;
use vcam::share::Reader;

const W: usize = 1920;
const H: usize = 1080;
/// How often to look for a picture, every 25 ms. Long, because a cloud computer without a graphics card is slow.
const PATIENCE: usize = 1200;
struct App { sim: Sim, run: Running, name: String, _dir: tempfile::TempDir }
impl App {
    async fn new(test: &str) -> Self {
        let (sim, dir) = (Sim::start().await, tempfile::tempdir().unwrap());
        let name = format!("Local\\GoCamTest-{}-{test}", std::process::id());
        let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let c = Config { output: Output::Share(name.clone()), camera: Some(sim.url()), save_dir: dir.path().into(), preview_port: port, poll: Duration::from_millis(40), ..Default::default() };
        let a = Self { sim, run: start(c, 0).await.unwrap(), name, _dir: dir };
        a.until("ready", |s| s.connected && s.output == "ready").await;
        a
    }
    async fn until(&self, what: &str, ok: impl Fn(&Snapshot) -> bool) {
        let mut rx = self.run.engine.watch();
        if tokio::time::timeout(Duration::from_secs(40), rx.wait_for(|s| ok(s))).await.is_err() { panic!("never happened: {what}\n{:?}", self.run.engine.snapshot()); }
    }
}
/// What an app that has the camera open does: ask for pictures all the time. True once `n` arrived.
async fn look(r: &Reader, n: usize) -> bool {
    let (mut b, mut got) = (vec![0u8; W * H * 3 / 2], 0);
    for _ in 0..PATIENCE {
        r.alive();
        let new = r.wait(0);
        if new && unsafe { r.copy_to(b.as_mut_ptr(), W, W, H) } {
            assert!(b[..W * H].iter().max() > Some(&180) && b[..W * H].iter().min() < Some(&60), "the test picture has bright and dark parts");
            got += 1;
            if got == n { return true; }
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn another_app_gets_the_picture_without_our_window() {
    let a = App::new("use").await;
    assert_eq!(a.sim.with(|c| c.webcam), None, "the camera rests until an app wants it");
    let r = Reader::create(&a.name).unwrap();
    assert!(look(&r, 20).await, "{:?}", a.run.engine.snapshot());
    assert_eq!(a.run.engine.snapshot().output, "used");
    // A new lens restarts the camera's video. The app must see it come back.
    a.run.engine.set_webcam(Some(2), None, None).await.unwrap();
    while r.wait(0) {}
    assert!(look(&r, 5).await, "after a lens change");
    // Neither does switching the graphics card off and on.
    for on in [false, true] { a.run.engine.set_gpu(on); while r.wait(0) {} assert!(look(&r, 20).await, "graphics card: {on}"); }
    drop(r);
    a.until("free again", |s| s.output == "ready").await;
    for _ in 0..100 { if a.sim.with(|c| c.webcam.is_none()) { return; } tokio::time::sleep(Duration::from_millis(100)).await; }
    panic!("the camera kept running with nobody watching");
}
/// The color part of the newest picture, as an app sees it.
async fn color(r: &Reader) -> Vec<u8> {
    let mut b = vec![0u8; W * H * 3 / 2];
    for _ in 0..PATIENCE {
        r.alive();
        if r.wait(0) && unsafe { r.copy_to(b.as_mut_ptr(), W, W, H) } { return b[W * H..].to_vec(); }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no picture");
}
#[tokio::test(flavor = "multi_thread")]
async fn other_apps_get_the_changed_colors_while_they_watch() {
    let a = App::new("look").await;
    let r = Reader::create(&a.name).unwrap();
    assert!(look(&r, 3).await);
    let colorful = |b: &[u8]| b.iter().filter(|v| v.abs_diff(128) > 12).count() * 100 / b.len();
    assert!(colorful(&color(&r).await) > 20, "the test picture has colors");
    a.run.engine.set_look(service::Look { filter: "grayscale".into(), ..Default::default() }).unwrap();
    let mut left = 100;
    for _ in 0..40 { left = colorful(&color(&r).await); if left == 0 { break; } }
    assert_eq!(left, 0, "grayscale reached the other app");
    a.run.engine.set_look(Default::default()).unwrap();
    for _ in 0..40 { if colorful(&color(&r).await) > 20 { return; } }
    panic!("the colors did not come back");
}
/// The newest picture's brightness, as an app sees it.
async fn light(r: &Reader) -> Vec<u8> {
    let mut b = vec![0u8; W * H * 3 / 2];
    for _ in 0..PATIENCE {
        r.alive();
        if r.wait(0) && unsafe { r.copy_to(b.as_mut_ptr(), W, W, H) } { b.truncate(W * H); return b; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no picture");
}
/// The brightness of both edges: the test picture has red on the left and light blue on the right. Something also moves
/// across them now and then, for a picture or two, so this takes the middle one of five.
async fn sides(r: &Reader) -> (i32, i32) {
    let (mut left, mut right) = (vec![], vec![]);
    for _ in 0..5 { let b = light(r).await; left.push(b[W * 700 + 40] as i32); right.push(b[W * 700 + W - 40] as i32); }
    left.sort();
    right.sort();
    (left[2], right[2])
}
#[tokio::test(flavor = "multi_thread")]
async fn other_apps_see_a_mirrored_and_a_frozen_picture() {
    let a = App::new("view").await;
    let r = Reader::create(&a.name).unwrap();
    assert!(look(&r, 3).await);
    let (left, right) = sides(&r).await;
    assert!(right > left + 60, "{left} {right}");
    a.run.engine.set_view(service::View { mirror: true, ..Default::default() });
    let mut now = (0, 0);
    for _ in 0..40 { now = sides(&r).await; if (now.0 - right).abs() < 6 && (now.1 - left).abs() < 6 { break; } }
    assert!((now.0 - right).abs() < 6 && (now.1 - left).abs() < 6, "{now:?}, before {left} {right}");
    a.run.engine.freeze(true);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let first = light(&r).await;
    // Longer than an old picture normally stays, and with the camera pulled out.
    a.sim.with(|c| { c.faults.offline = true; c.unplug() });
    for _ in 0..60 { r.alive(); tokio::time::sleep(Duration::from_millis(100)).await; }
    assert!(light(&r).await == first, "the same picture, still there");
    a.sim.with(|c| c.faults.offline = false);
    a.run.engine.freeze(false);
    for _ in 0..200 { if light(&r).await != first { return; } }
    panic!("the picture did not go on");
}
#[tokio::test(flavor = "multi_thread")]
async fn unplugging_leaves_the_camera_in_place_and_it_recovers() {
    let a = App::new("plug").await;
    let r = Reader::create(&a.name).unwrap();
    assert!(look(&r, 3).await);
    a.sim.with(|c| { c.faults.offline = true; c.unplug() });
    let keep = async { loop { r.alive(); tokio::time::sleep(Duration::from_millis(100)).await; } };
    tokio::select! { _ = keep => {}, _ = a.until("disconnected, still there for apps", |s| !s.connected && s.output == "used") => {} }
    a.sim.with(|c| c.faults.offline = false);
    while r.wait(0) {}
    assert!(look(&r, 5).await, "back by itself");
}
#[tokio::test(flavor = "multi_thread")]
async fn closing_the_app_stops_it() {
    let a = App::new("close").await;
    let r = Reader::create(&a.name).unwrap();
    assert!(look(&r, 3).await);
    a.run.engine.shutdown().await;
    while r.wait(0) {}
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!r.wait(0), "no more pictures");
    assert_eq!(a.sim.with(|c| (c.webcam, c.usb)), (None, false));
}
#[tokio::test]
async fn off_by_default() {
    let (sim, dir) = (Sim::start().await, tempfile::tempdir().unwrap());
    let run = start(Config { camera: Some(sim.url()), save_dir: dir.path().into(), preview: false, ..Default::default() }, 0).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(run.engine.snapshot().output, "");
}
