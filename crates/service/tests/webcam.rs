//! The Webcam tab against the simulated camera.
use service::{start, Config, Mode, Running, Snapshot};
use sim::Sim;
use std::time::Duration;

struct App { sim: Sim, run: Running, dir: tempfile::TempDir }
impl App {
    async fn new(video: bool) -> Self { Self::with(Sim::start().await, video).await }
    async fn with(sim: Sim, video: bool) -> Self { Self::again(sim, video, tempfile::tempdir().unwrap()).await }
    async fn again(sim: Sim, video: bool, dir: tempfile::TempDir) -> Self {
        let port = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let c = Config { camera: Some(sim.url()), save_dir: dir.path().into(), data_dir: Some(dir.path().join("data")), preview: video, preview_port: port, poll: Duration::from_millis(40), ..Default::default() };
        let a = Self { sim, run: start(c, 0).await.unwrap(), dir };
        a.until("connected", |s| s.connected).await;
        a
    }
    async fn until(&self, what: &str, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let mut rx = self.run.engine.watch();
        let seen = tokio::time::timeout(Duration::from_secs(20), rx.wait_for(|s| ok(s))).await.ok().map(|s| s.unwrap().clone());
        seen.unwrap_or_else(|| panic!("never happened: {what}\n{:?}", self.run.engine.snapshot()))
    }
    async fn camera_until(&self, what: &str, ok: impl Fn(&mut sim::Inner) -> bool) {
        for _ in 0..100 {
            if self.sim.with(|c| ok(c)) { return; }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("never happened: {what}");
    }
    fn files(&self) -> Vec<std::path::PathBuf> { std::fs::read_dir(self.dir.path()).unwrap().map(|f| f.unwrap().path()).filter(|p| p.is_file()).collect() }
    /// Live on the Recording tab, set to record to this computer.
    async fn computer() -> (Self, tokio::sync::broadcast::Receiver<std::sync::Arc<service::Frame>>) {
        let a = Self::new(true).await;
        let f = a.run.engine.frames.subscribe();
        a.until("live", |s| s.preview_live).await;
        assert_eq!(a.post("mode", serde_json::json!({"mode": "computer"})).await.0, 200);
        (a, f)
    }
    async fn post(&self, path: &str, body: serde_json::Value) -> (u16, String) {
        let r = reqwest::Client::new().post(format!("http://{}/api/{path}", self.run.addr)).header("x-token", &self.run.token).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap())
    }
}

#[tokio::test]
async fn opens_as_a_webcam_and_shows_the_picture() {
    let sim = Sim::start().await;
    sim.with(|c| c.put(43, 0));
    let a = App::with(sim, true).await;
    let s = a.run.engine.snapshot();
    assert_eq!((s.mode, s.webcam.lens, s.webcam.res), (Mode::Webcam, 4, 12), "Linear, whatever the camera had");
    let mut f = a.run.engine.frames.subscribe();
    let pic = tokio::time::timeout(Duration::from_secs(20), f.recv()).await.expect("no picture").unwrap();
    assert!(pic.key && pic.data.starts_with(&[0, 0, 0, 1]), "starts with a picture that can be shown by itself");
    let next = f.recv().await.unwrap();
    assert!((30_000..50_000).contains(&(next.micros - pic.micros)), "25 pictures a second");
    assert_eq!(a.sim.with(|c| (c.webcam, c.usb)), (Some((12, 4)), false));
    assert!(!a.run.engine.snapshot().recording);
}
/// One after another, because these models all send to the same port.
#[tokio::test]
async fn older_cameras_work_as_a_webcam_with_the_commands_they_have() {
    for (model, mini) in [(11, false), (11, true), (10, false), (9, false)] {
        let sim = Sim::start().await;
        sim.with(|c| { c.faults.older = model; c.faults.mini = mini; });
        let a = App::with(sim, true).await;
        let f = a.run.engine.frames.subscribe();
        let s = a.until("live", |s| s.connected && s.preview_live).await;
        assert_eq!((s.model.as_str(), s.webcam.lens), ("GoPro", 4), "HERO{model}");
        assert_eq!(a.post("webcam", serde_json::json!({"lens": 2, "res": 7})).await.0, 200);
        a.camera_until("narrow, 720p", |c| c.webcam == Some((7, 2))).await;
        a.until("live again", |s| s.preview_live).await;
        a.sim.with(|c| { c.faults.offline = true; c.unplug() });
        a.until("unplugged", |s| !s.connected).await;
        a.sim.with(|c| c.faults.offline = false);
        a.until("back by itself", |s| s.connected && s.preview_live).await;
        drop(f);
        a.run.engine.shutdown().await;
        assert_eq!(a.sim.with(|c| c.webcam), None);
    }
}
#[tokio::test]
async fn the_camera_rests_while_nobody_watches() {
    let a = App::new(true).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(a.sim.with(|c| c.webcam), None, "not started without a viewer");
    let f = a.run.engine.frames.subscribe();
    a.until("live", |s| s.preview_live).await;
    drop(f);
    a.camera_until("stopped after the viewer left", |c| c.webcam.is_none()).await;
    let _f = a.run.engine.frames.subscribe();
    a.until("live again", |s| s.preview_live).await;
}
#[tokio::test]
async fn changes_lens_quality_and_flicker_while_live() {
    let a = App::new(true).await;
    let _f = a.run.engine.frames.subscribe();
    a.until("live", |s| s.preview_live).await;
    assert_eq!(a.post("webcam", serde_json::json!({"lens": 2})).await.0, 200);
    a.camera_until("narrow", |c| c.webcam == Some((12, 2))).await;
    assert_eq!(a.post("webcam", serde_json::json!({"res": 7})).await.0, 200);
    a.camera_until("720p, still narrow", |c| c.webcam == Some((7, 2))).await;
    assert_eq!(a.post("webcam", serde_json::json!({"hz": 2})).await.0, 200);
    a.camera_until("60 Hz and running", |c| c.setting(134) == 2 && c.webcam == Some((7, 2)) && !c.usb).await;
    a.until("live again", |s| s.preview_live && s.settings[&134] == 2).await;
}
#[tokio::test]
async fn refuses_options_the_webcam_does_not_have() {
    let a = App::new(false).await;
    for b in [r#"{"lens":9}"#, r#"{"res":1}"#, r#"{"hz":1}"#] {
        let (code, why) = a.post("webcam", serde_json::from_str(b).unwrap()).await;
        assert!(code == 409 && why.contains("does not have"), "{b} {why}");
    }
    assert!(a.sim.with(|c| !c.calls.iter().any(|p| p.contains("webcam/start"))));
}
#[tokio::test]
async fn tabs_switch_the_camera_both_ways() {
    let a = App::new(true).await;
    let _f = a.run.engine.frames.subscribe();
    a.until("webcam live", |s| s.preview_live).await;
    let (code, why) = a.post("record", serde_json::json!({})).await;
    assert!(code == 409 && why.contains("Recording tab"), "{why}");
    assert_eq!(a.post("mode", serde_json::json!({"mode": "record"})).await.0, 200);
    assert_eq!(a.sim.with(|c| (c.webcam, c.usb)), (None, true));
    a.until("preview live", |s| s.mode == Mode::Record && s.preview_live).await;
    assert_eq!(a.post("webcam", serde_json::json!({"lens": 0})).await.0, 409);
    assert_eq!(a.post("record", serde_json::json!({})).await.0, 200);
    let (code, why) = a.post("mode", serde_json::json!({"mode": "webcam"})).await;
    assert!(code == 409 && why.contains("Stop recording first"), "{why}");
    assert_eq!(a.post("stop", serde_json::json!({})).await.0, 200);
    assert_eq!(a.post("mode", serde_json::json!({"mode": "webcam"})).await.0, 200);
    a.until("webcam live again", |s| s.mode == Mode::Webcam && s.preview_live).await;
    assert_eq!(a.sim.with(|c| c.usb), false);
}
#[tokio::test]
async fn says_why_there_is_no_picture_and_recovers() {
    let sim = Sim::start().await;
    sim.with(|c| c.faults.refuse_webcam = true);
    let a = App::with(sim, true).await;
    let _f = a.run.engine.frames.subscribe();
    let s = a.until("explained", |s| s.video_error.is_some()).await;
    assert!(s.video_error.unwrap().contains("did not start its webcam"));
    a.sim.with(|c| c.faults.refuse_webcam = false);
    a.until("recovered", |s| s.preview_live && s.video_error.is_none()).await;
}
#[tokio::test]
async fn never_interrupts_a_recording_that_is_already_running() {
    let sim = Sim::start().await;
    reqwest::get(format!("{}/gopro/camera/shutter/start", sim.url())).await.unwrap();
    let a = App::with(sim, false).await;
    assert_eq!(a.run.engine.snapshot().mode, Mode::Record);
    assert!(a.sim.with(|c| c.recording()));
}
#[tokio::test]
async fn takes_over_a_webcam_left_running() {
    let sim = Sim::start().await;
    sim.with(|c| c.webcam = Some((12, 0)));
    let a = App::with(sim, false).await;
    assert_eq!(a.sim.with(|c| c.webcam), None);
}
#[tokio::test]
async fn survives_being_unplugged() {
    let a = App::new(true).await;
    let _f = a.run.engine.frames.subscribe();
    a.until("live", |s| s.preview_live).await;
    a.post("webcam", serde_json::json!({"res": 7})).await;
    // Unplugging also stops the pictures.
    a.sim.with(|c| c.faults.offline = true);
    a.sim.with(|c| c.unplug());
    a.until("disconnected", |s| !s.connected).await;
    assert_eq!(a.post("webcam", serde_json::json!({"lens": 0})).await.0, 409);
    a.sim.with(|c| c.faults.offline = false);
    let s = a.until("back by itself", |s| s.connected && s.preview_live).await;
    assert_eq!((s.mode, s.webcam.res), (Mode::Webcam, 7), "remembers the choice");
}
#[tokio::test]
async fn leaves_webcam_mode_on_exit() {
    let a = App::new(true).await;
    let _f = a.run.engine.frames.subscribe();
    a.until("live", |s| s.preview_live).await;
    a.run.engine.shutdown().await;
    a.sim.with(|c| {
        assert_eq!((c.webcam, c.usb), (None, false));
        assert!(c.calls.iter().any(|p| p == "/gopro/webcam/exit"));
        for p in &c.calls { assert!(!p.contains("pdate") && !p.contains("delete"), "{p}"); }
    });
}

#[tokio::test]
async fn remembers_the_users_choices_for_the_next_start() {
    let a = App::new(false).await;
    assert_eq!(a.post("webcam", serde_json::json!({"lens": 2, "res": 7})).await.0, 200);
    assert_eq!(a.post("look", serde_json::json!({"warm": 0.4, "sharp": 0.3, "filter": "grayscale", "mix": 0.5})).await.0, 200);
    a.post("auto-copy", serde_json::json!({"on": false})).await;
    a.post("gpu", serde_json::json!({"on": false})).await;
    let was = a.run.engine.snapshot();
    let file = a.dir.path().join("data/settings.json");
    for _ in 0..50 { if std::fs::read_to_string(&file).is_ok_and(|t| t.contains("grayscale")) { break; } tokio::time::sleep(Duration::from_millis(100)).await; }
    assert!(file.exists(), "saved without waiting for a clean exit");
    a.run.engine.shutdown().await;
    let b = App::again(Sim::start().await, false, a.dir).await;
    let s = b.run.engine.snapshot();
    assert_eq!((s.webcam, &s.look, s.auto_copy, s.gpu), (was.webcam, &was.look, false, false));
    assert_eq!((s.webcam.lens, s.webcam.res, s.look.warm), (2, 7, 0.4));
    assert!(b.run.engine.grade().is_some(), "and uses them at once");
}
#[tokio::test]
async fn colors_come_back_as_a_table_and_bad_ones_are_refused() {
    let a = App::new(false).await;
    let get = |p: &'static str| { let (u, t) = (format!("http://{}/api/{p}", a.run.addr), a.run.token.clone()); async move { let r = reqwest::Client::new().get(u).header("x-token", t).send().await.unwrap(); (r.status().as_u16(), r.bytes().await.unwrap()) } };
    assert_eq!(get("look").await.0, 204, "nothing changed, nothing to do");
    assert_eq!(a.post("look", serde_json::json!({"exp": 0.5})).await.0, 200);
    let (code, bytes) = get("look").await;
    assert_eq!((code, bytes.len()), (200, 33 * 33 * 33 * 8));
    let r = reqwest::Client::new().post(format!("http://{}/api/look/try", a.run.addr)).header("x-token", &a.run.token).json(&serde_json::json!({"filter": "grayscale"})).send().await.unwrap();
    assert_eq!(r.bytes().await.unwrap().len(), 17 * 17 * 17 * 8);
    assert_eq!(a.run.engine.snapshot().look.filter, "none", "a thumbnail changes nothing");
    assert_eq!(a.post("look/try", serde_json::json!({"filter": "file:gone"})).await.0, 409);
    let (code, why) = a.post("look", serde_json::json!({"filter": "nope"})).await;
    assert!(code == 409 && why.contains("no such filter"), "{why}");
    assert_eq!(a.run.engine.snapshot().look.exp, 0.5, "a refused change leaves the look alone");
    assert_eq!(a.post("look", serde_json::json!({})).await.0, 204);
    assert!(a.run.engine.grade().is_none());
}
#[tokio::test]
async fn saves_replaces_and_deletes_the_users_presets() {
    let a = App::new(false).await;
    let name = |n: &str| serde_json::json!({ "name": n });
    a.post("look", serde_json::json!({"exp": 0.2, "w": [[0.1, 0, 0], [0, 0, 0], [0, 0, 0]]})).await;
    assert_eq!(a.post("look/save", name("  Evening ")).await.0, 200);
    a.post("webcam", serde_json::json!({"lens": 2})).await;
    a.post("look", serde_json::json!({"filter": "mono"})).await;
    a.post("look/save", name("Stream")).await;
    a.post("look", serde_json::json!({"exp": 0.4})).await;
    a.post("look/save", name("stream")).await;
    let p = a.run.engine.snapshot().own_presets;
    assert_eq!(p.iter().map(|p| (p.name.as_str(), p.look.exp, p.lens)).collect::<Vec<_>>(), [("Evening", 0.2, 4), ("stream", 0.4, 2)]);
    let (code, why) = a.post("look/save", name("   ")).await;
    assert!(code == 409 && why.contains("name"), "{why}");
    // They survive an unplugged camera and a restart.
    a.sim.with(|c| c.faults.offline = true);
    a.until("disconnected", |s| !s.connected).await;
    assert_eq!(a.run.engine.snapshot().own_presets, p);
    a.post("look/delete", name("Evening")).await;
    a.run.engine.shutdown().await;
    let b = App::again(Sim::start().await, false, a.dir).await;
    assert_eq!(b.run.engine.snapshot().own_presets, p[1..]);
    for i in 0..60 { let _ = b.run.engine.save_preset(&format!("n{i}")); }
    assert_eq!(b.run.engine.snapshot().own_presets.len(), 50);
}
#[tokio::test]
async fn position_is_cleaned_remembered_and_part_of_presets_and_hotkeys_use_them() {
    let a = App::new(false).await;
    let (code, place) = a.post("view", serde_json::json!({"zoom": 2, "x": 1, "turn": 6})).await;
    assert_eq!((code, serde_json::from_str::<Vec<f32>>(&place).unwrap().len()), (200, 6));
    let mine = service::View { zoom: 2., x: 1., turn: 2, ..Default::default() };
    assert_eq!(a.run.engine.snapshot().view, mine);
    a.post("webcam", serde_json::json!({"lens": 2})).await;
    a.post("look/save", serde_json::json!({"name": "Close"})).await;
    a.post("view", serde_json::json!({})).await;
    a.post("webcam", serde_json::json!({"lens": 4})).await;
    assert_eq!(a.run.engine.snapshot().view, Default::default());
    a.run.engine.hotkey(Some(0)).await.unwrap();
    let s = a.run.engine.snapshot();
    assert_eq!((s.view, s.webcam.lens), (mine, 2));
    a.run.engine.hotkey(Some(5)).await.unwrap(); // no such preset: nothing happens
    a.run.engine.hotkey(None).await.unwrap();
    assert!(a.run.engine.snapshot().frozen);
    a.run.engine.hotkey(None).await.unwrap();
    assert!(!a.run.engine.snapshot().frozen);
    let (code, why) = a.post("look/use", serde_json::json!({"name": "Gone"})).await;
    assert!(code == 409 && why.contains("no longer"), "{why}");
    a.post("hotkeys", serde_json::json!({"on": true})).await;
    a.post("freeze", serde_json::json!({"on": true})).await;
    a.run.engine.shutdown().await;
    let b = App::again(Sim::start().await, false, a.dir).await.run.engine.snapshot();
    assert_eq!((b.view, b.place, b.hotkeys, b.frozen), (mine, mine.place(), true, false), "a frozen picture is not kept");
}
#[tokio::test]
async fn adds_the_users_own_filter() {
    let a = App::new(false).await;
    let (code, why) = a.post("look/filter", serde_json::json!({"name": "bad.cube", "text": "hello"})).await;
    assert!(code == 409 && why.contains("not a .cube"), "{why}");
    // Larger than what a web server takes by default.
    let n = 65;
    let text = format!("LUT_3D_SIZE {n}\n") + &(0..n * n * n).map(|i| format!("{:.6} {:.6} {:.6}\n", 1. - (i % n) as f32 / 64., 1. - (i / n % n) as f32 / 64., 1. - (i / n / n) as f32 / 64.)).collect::<String>();
    assert!(text.len() > 3_000_000);
    assert_eq!(a.post("look/filter", serde_json::json!({"name": "Negative.cube", "text": text})).await.0, 200);
    let s = a.run.engine.snapshot();
    assert_eq!((s.look.filter.as_str(), s.filters.as_slice()), ("file:Negative", &["Negative".to_string()][..]));
    assert!((a.run.engine.grade().unwrap().table.at([1., 0., 0.])[0]).abs() < 0.01);
    a.run.engine.shutdown().await;
    std::fs::remove_file(a.dir.path().join("data/filters/Negative.cube")).unwrap();
    let b = App::again(Sim::start().await, false, a.dir).await;
    assert_eq!(b.run.engine.snapshot().look.filter, "none", "a removed file does not stop the app");
}

#[tokio::test]
async fn deletes_an_added_filter_and_frees_its_name() {
    let a = App::new(false).await;
    let cube = |v: &str| "LUT_3D_SIZE 2\n".to_string() + &format!("{v} {v} {v}\n").repeat(8);
    let add = |v: &'static str| a.post("look/filter", serde_json::json!({"name": "Mine.cube", "text": cube(v)}));
    assert_eq!(add("0").await.0, 200);
    a.post("look/save", serde_json::json!({"name": "Dark"})).await;
    let (code, why) = a.post("look/filter/delete", serde_json::json!({"name": "../settings"})).await;
    assert!(code == 409 && why.contains("no longer there"), "{why}");
    assert_eq!(a.post("look/filter/delete", serde_json::json!({"name": "Mine"})).await.0, 200);
    let s = a.run.engine.snapshot();
    assert_eq!((s.look.filter.as_str(), s.filters.len(), s.own_presets[0].look.filter.as_str()), ("none", 0, "none"));
    assert!(a.run.engine.grade().is_none(), "the picture is plain again");
    assert_eq!(a.post("look/use", serde_json::json!({"name": "Dark"})).await.0, 200);
    assert_eq!(a.post("look/filter/delete", serde_json::json!({"name": "Mine"})).await.0, 409, "already gone");
    // Another file under the same name must not bring back the old colors.
    assert_eq!(add("1").await.0, 200);
    assert!(a.run.engine.grade().unwrap().table.at([0., 0., 0.])[0] > 0.9);
}

/// Kind and length in seconds of everything inside a video file.
fn inside(f: &std::path::Path) -> (Vec<String>, f64) {
    let o = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_name:format=duration", "-of", "json"]).arg(f).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let kinds = v["streams"].as_array().unwrap().iter().map(|s| s["codec_name"].as_str().unwrap().to_string()).collect();
    (kinds, v["format"]["duration"].as_str().unwrap().parse().unwrap())
}
#[tokio::test]
async fn records_picture_and_sound_to_this_computer() {
    let (a, viewer) = App::computer().await;
    assert_eq!(a.post("record", serde_json::json!({})).await.0, 200);
    for (path, body) in [("webcam", r#"{"lens":0}"#), ("mode", r#"{"mode":"webcam"}"#)] {
        let (code, why) = a.post(path, serde_json::from_str(body).unwrap()).await;
        assert!(code == 409 && why.contains("Stop recording first"), "{why}");
    }
    drop(viewer); // closing the window must not end the recording
    a.until("counting", |s| s.recording && s.record_seconds >= 3).await;
    assert_eq!(a.post("stop", serde_json::json!({})).await.0, 200);
    let s = a.run.engine.snapshot();
    assert!(!s.recording && s.copy.as_ref().is_some_and(|c| c.done && c.name.ends_with(".mp4")), "{:?}", s.copy);
    let f = a.files();
    assert_eq!(f.len(), 1, "no leftovers: {f:?}");
    let (kinds, seconds) = inside(&f[0]);
    assert!(kinds.contains(&"h264".into()) && kinds.contains(&"aac".into()), "{kinds:?}");
    assert!((2.0..6.0).contains(&seconds), "{seconds}");
    assert!(!a.sim.with(|c| c.calls.iter().any(|p| p.contains("shutter"))), "never touches the camera's own recording");
}
#[tokio::test]
async fn keeps_the_recording_when_the_camera_is_unplugged() {
    let (a, _f) = App::computer().await;
    a.post("record", serde_json::json!({})).await;
    a.until("counting", |s| s.record_seconds >= 2).await;
    a.sim.with(|c| { c.faults.offline = true; c.unplug() });
    a.until("saved", |s| !s.recording && s.copy.as_ref().is_some_and(|c| c.done)).await;
    assert!(inside(&a.files()[0]).1 > 1.0);
}
#[tokio::test]
async fn closing_the_app_finishes_the_recording() {
    let (a, _f) = App::computer().await;
    a.post("record", serde_json::json!({})).await;
    a.until("counting", |s| s.record_seconds >= 2).await;
    a.run.engine.shutdown().await;
    let f = a.files();
    assert!(f.len() == 1 && inside(&f[0]).1 > 1.0, "{f:?}");
}
#[tokio::test]
async fn will_not_record_without_a_picture() {
    let a = App::new(false).await;
    a.post("mode", serde_json::json!({"mode": "computer"})).await;
    let (code, why) = a.post("record", serde_json::json!({})).await;
    assert!(code == 409 && why.contains("Wait for the live picture"), "{why}");
    assert!(a.files().is_empty());
}
