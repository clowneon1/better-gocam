use service::{start, Config, Mode, Running, Snapshot};
use sim::Sim;
use std::{path::Path, time::Duration};

struct App { sim: Sim, run: Running, dir: tempfile::TempDir, http: reqwest::Client }
impl App {
    async fn new() -> Self { Self::with(Sim::start().await).await }
    async fn with(sim: Sim) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let c = Config { mode: Mode::Record, camera: Some(sim.url()), save_dir: dir.path().into(), preview: false, poll: Duration::from_millis(40), ..Default::default() };
        let run = start(c, 0).await.unwrap();
        Self { sim, run, dir, http: reqwest::Client::new() }
    }
    async fn ready() -> Self { let a = Self::new().await; a.until("connected", |s| s.connected).await; a }
    async fn until(&self, what: &str, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut rx = self.run.engine.watch();
        let seen = tokio::time::timeout(Duration::from_secs(8), rx.wait_for(|s| ok(s))).await.ok().map(|s| s.unwrap().clone());
        seen.unwrap_or_else(|| panic!("never happened: {what}\n{:?}", self.run.engine.snapshot()))
    }
    async fn post(&self, path: &str, body: serde_json::Value) -> (u16, String) {
        let r = self.http.post(format!("http://{}/api/{path}", self.run.addr)).header("x-token", &self.run.token).json(&body).send().await.unwrap();
        let code = r.status().as_u16();
        (code, r.json::<serde_json::Value>().await.unwrap()["error"].as_str().unwrap_or_default().into())
    }
    async fn go(&self, path: &str) -> (u16, String) { self.post(path, serde_json::json!({})).await }
}
fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

#[tokio::test]
async fn connects_and_describes_the_camera() {
    let a = App::ready().await;
    let s = a.run.engine.snapshot();
    assert_eq!((s.model.as_str(), s.group.as_str(), s.preset, s.battery), ("HERO12 Black", "video", 8, None));
    assert_eq!(s.presets.len(), 13);
    assert!(s.labels[&121].iter().any(|c| c.name == "HyperView"));
    assert_eq!(s.clock_wrong.as_deref(), Some("2016-01-01T00:04"));
    assert!(a.sim.with(|c| c.usb));
}
#[tokio::test]
async fn records_then_copies_the_original() {
    let a = App::ready().await;
    assert_eq!(a.go("record").await.0, 200);
    assert!(a.run.engine.snapshot().recording);
    assert_eq!(a.go("highlight").await.0, 200);
    assert_eq!(a.sim.with(|c| c.highlights), 1);
    assert_eq!(a.go("stop").await.0, 200);
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
    assert_eq!(names(a.dir.path()), ["GX011984.MP4"]);
    assert!(std::fs::read(a.dir.path().join("GX011984.MP4")).unwrap() == sim::file_bytes());
}
/// A camera from before the HERO12, connected on the Recording tab.
async fn older(model: u32) -> App {
    let sim = Sim::start().await;
    sim.with(|c| c.faults.older = model);
    let a = App::with(sim).await;
    a.until("connected", |s| s.connected).await;
    a
}
#[tokio::test]
async fn older_cameras_record_and_the_right_file_is_copied() {
    for model in [11, 10] {
        let a = older(model).await;
        let s = a.run.engine.snapshot();
        assert!(!s.labels.contains_key(&108) && s.labels.contains_key(&2), "HERO{model}: only settings it has");
        assert_eq!(s.clock_wrong.is_some(), model == 11);
        for n in 1984..1986 {
            assert_eq!(a.go("record").await.0, 200, "HERO{model}");
            assert_eq!(a.go("highlight").await.0, 200);
            assert_eq!(a.go("stop").await.0, 200);
            let name = format!("GX01{n}.MP4");
            a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done && c.name == name)).await;
        }
        assert_eq!(names(a.dir.path()), ["GX011984.MP4", "GX011985.MP4"]);
        assert!(std::fs::read(a.dir.path().join("GX011985.MP4")).unwrap() == sim::file_bytes());
        assert!(!a.sim.with(|c| c.calls.iter().any(|p| p.contains("last_captured"))), "never asks for what it does not have");
    }
}
#[tokio::test]
async fn asking_an_older_camera_what_fits_changes_nothing() {
    let a = older(11).await;
    let before = a.sim.with(|c| c.setting(2));
    assert_eq!(a.run.engine.allowed(2).await.unwrap(), None, "it cannot say");
    assert_eq!(a.sim.with(|c| c.setting(2)), before);
    assert!(!a.sim.with(|c| c.calls.iter().any(|p| p.contains("setting=2&option=9"))), "1080p is a real choice there");
    assert_eq!(a.post("setting", serde_json::json!({"setting": 2, "option": 1})).await.0, 200);
    assert_eq!(a.sim.with(|c| c.setting(2)), 1);
}
#[tokio::test]
async fn a_hero9_is_started_by_its_button_and_copied_all_the_same() {
    let a = older(9).await;
    let (code, why) = a.go("record").await;
    assert!(code == 409 && why.contains("its own shutter button"), "{why}");
    // Its button does the same as the command this model does not have.
    for mode in ["start", "stop"] {
        a.sim.with(|c| c.faults.older = 0);
        reqwest::get(format!("{}/gopro/camera/shutter/{mode}", a.sim.url())).await.unwrap();
        a.sim.with(|c| c.faults.older = 9);
        a.until(mode, |s| s.recording == (mode == "start")).await;
    }
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
    assert_eq!(names(a.dir.path()), ["GX011984.MP4"]);
}
#[tokio::test]
async fn a_recording_stopped_on_the_camera_is_copied_too() {
    let a = App::ready().await;
    a.go("record").await;
    reqwest::get(format!("{}/gopro/camera/shutter/stop", a.sim.url())).await.unwrap();
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(names(a.dir.path()), ["GX011984.MP4"], "copied exactly once");
}
#[tokio::test]
async fn a_cut_copy_resumes_and_is_complete() {
    let a = App::ready().await;
    a.sim.with(|c| c.faults.cut_downloads = 3);
    a.go("record").await;
    a.go("stop").await;
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
    assert!(std::fs::read(a.dir.path().join("GX011984.MP4")).unwrap() == sim::file_bytes());
}
#[tokio::test]
async fn existing_files_are_never_overwritten() {
    let a = App::ready().await;
    std::fs::write(a.dir.path().join("GX011984.MP4"), "mine").unwrap();
    a.go("record").await;
    a.go("stop").await;
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
    assert_eq!(std::fs::read(a.dir.path().join("GX011984.MP4")).unwrap(), b"mine");
    assert_eq!(names(a.dir.path()), ["GX011984 (2).MP4", "GX011984.MP4"]);
}
#[tokio::test]
async fn auto_copy_can_be_turned_off() {
    let a = App::ready().await;
    a.post("auto-copy", serde_json::json!({"on": false})).await;
    a.go("record").await;
    a.go("stop").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(names(a.dir.path()).is_empty() && a.run.engine.snapshot().copy.is_none());
}
#[tokio::test]
async fn takes_a_photo() {
    let a = App::ready().await;
    assert_eq!(a.post("preset", serde_json::json!({"id": 65536})).await.0, 200);
    assert_eq!(a.run.engine.snapshot().group, "photo");
    assert_eq!(a.go("record").await.0, 200);
    assert!(!a.run.engine.snapshot().recording);
    a.until("copied", |s| s.copy.as_ref().is_some_and(|c| c.done)).await;
}
#[tokio::test]
async fn changes_settings_and_explains_refusals() {
    let a = App::ready().await;
    assert_eq!(a.post("setting", serde_json::json!({"setting": 2, "option": 100})).await.0, 200);
    assert_eq!(a.run.engine.snapshot().settings[&2], 100);
    let (code, why) = a.post("setting", serde_json::json!({"setting": 3, "option": 0})).await;
    assert!(code == 409 && why.contains("It allows: "), "{why}");
    let mut can = a.run.engine.allowed(3).await.unwrap().unwrap();
    can.sort(); // the camera promises no order
    assert_eq!(can, [6, 9, 10]);
    assert_eq!(a.post("setting", serde_json::json!({"setting": 59, "option": 0})).await.0, 409, "not a Studio setting");
}
#[tokio::test]
async fn settings_are_locked_while_recording() {
    let a = App::ready().await;
    a.go("record").await;
    let (code, why) = a.post("setting", serde_json::json!({"setting": 2, "option": 1})).await;
    assert!(code == 409 && why.contains("locked"), "{why}");
}
#[tokio::test]
async fn explains_why_it_cannot_record() {
    let a = App::ready().await;
    a.sim.with(|c| c.faults.hot = true);
    assert!(a.go("record").await.1.contains("too hot"));
    a.sim.with(|c| { c.faults.hot = false; c.faults.no_card = true });
    assert!(a.go("record").await.1.contains("no memory card"));
    a.sim.with(|c| { c.faults.no_card = false; c.faults.ignore_shutter = true });
    assert!(a.go("record").await.1.contains("did not start"));
    a.sim.with(|c| { c.faults.ignore_shutter = false; c.faults.refuse_shutter = true });
    let (code, why) = a.go("record").await;
    assert!(code == 409 && why.contains("shutter button") && !why.contains("500"), "{why}");
    a.sim.with(|c| c.faults.refuse_shutter = false);
    assert_eq!(a.go("record").await.0, 200, "works again once the camera does");
}
#[tokio::test]
async fn reconnects_after_being_unplugged() {
    let a = App::ready().await;
    a.sim.with(|c| c.faults.offline = true);
    a.until("disconnected", |s| !s.connected).await;
    assert_eq!(a.go("record").await, (409, "The camera is not connected.".into()));
    a.sim.with(|c| c.faults.offline = false);
    a.until("reconnected", |s| s.connected).await;
}
#[tokio::test]
async fn sets_the_clock_only_when_asked() {
    let a = App::ready().await;
    assert!(!a.sim.with(|c| c.calls.iter().any(|p| p.contains("set_date_time"))));
    assert_eq!(a.go("clock").await.0, 200);
    assert_eq!(a.run.engine.snapshot().clock_wrong, None);
}
#[tokio::test]
async fn strangers_are_refused() {
    let a = App::ready().await;
    let url = format!("http://{}/api/state", a.run.addr);
    assert_eq!(a.http.get(&url).send().await.unwrap().status(), 401);
    assert_eq!(a.http.get(format!("{url}?token=wrong")).send().await.unwrap().status(), 401);
    assert_eq!(a.http.post(format!("http://{}/api/record?token={}", a.run.addr, a.run.token)).send().await.unwrap().status(), 401, "actions need the header");
    assert_eq!(a.http.get(&url).header("x-token", &a.run.token).header("host", "evil.example").send().await.unwrap().status(), 403);
}
#[tokio::test]
async fn never_sends_a_dangerous_command() {
    let a = App::ready().await;
    a.go("record").await;
    a.go("stop").await;
    a.go("clock").await;
    a.run.engine.shutdown().await;
    a.sim.with(|c| {
        for p in &c.calls { assert!(!p.contains("pdate") && !p.contains("delete"), "{p}"); }
        assert!(!c.usb, "USB control is released on exit");
    });
}
#[tokio::test]
async fn shows_the_live_picture() {
    let sim = Sim::start().await;
    let dir = tempfile::tempdir().unwrap();
    let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let c = Config { mode: Mode::Record, camera: Some(sim.url()), save_dir: dir.path().into(), preview_port: port, ..Default::default() };
    let run = start(c, 0).await.unwrap();
    let mut f = run.engine.frames.subscribe();
    let pic = tokio::time::timeout(Duration::from_secs(20), f.recv()).await.expect("no picture arrived").unwrap();
    assert!(pic.key && pic.data.starts_with(&[0, 0, 0, 1]));
}

#[tokio::test]
async fn keeps_its_address_between_launches_but_starts_anyway_if_it_is_taken() {
    let cfg = || service::Config { camera: Some("http://127.0.0.1:9".into()), ..Default::default() };
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let first = service::start_preferring(cfg(), free).await.unwrap();
    assert_eq!(first.addr.port(), free);
    let second = service::start_preferring(cfg(), free).await.unwrap();
    assert_ne!(second.addr.port(), free);
}
