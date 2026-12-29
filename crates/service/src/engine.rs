use crate::{copy, preview};
use bytes::Bytes;
use camera::{CameraError, Client, Clock, Preset, State};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex},
    time::Duration,
};
use tokio::sync::{watch, Mutex as Slow};

#[derive(Clone)]
pub struct Config {
    /// A fixed camera address. None looks for one over USB.
    pub camera: Option<String>,
    pub save_dir: PathBuf,
    pub preview_port: u16,
    pub preview: bool,
    pub poll: Duration,
}
impl Default for Config {
    fn default() -> Self {
        let videos = dirs::video_dir().or_else(dirs::home_dir).unwrap_or_default();
        Self { camera: None, save_dir: videos.join("GoPro"), preview_port: 8556, preview: true, poll: Duration::from_millis(1000) }
    }
}

#[derive(Clone, Serialize, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Copy { pub name: String, pub percent: u8, pub done: bool, pub error: Option<String>, pub files: usize }

/// Everything the interface shows.
#[derive(Clone, Serialize, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub connected: bool,
    pub model: String,
    pub firmware: String,
    pub battery: Option<i64>,
    pub hot: bool,
    pub busy: bool,
    pub recording: bool,
    pub record_seconds: i64,
    /// "ok", "full", "missing" or "error"
    pub card: String,
    pub seconds_left: i64,
    pub photos_left: i64,
    /// "video", "photo" or "timelapse"
    pub group: String,
    pub preset: i64,
    pub presets: Vec<Preset>,
    pub settings: HashMap<i64, i64>,
    /// Names the camera gives its options, by setting.
    pub labels: HashMap<i64, Vec<camera::Choice>>,
    /// Set when the camera clock is more than two minutes off: what it reads.
    pub clock_wrong: Option<String>,
    pub copy: Option<Copy>,
    pub auto_copy: bool,
    pub save_dir: String,
    pub preview_live: bool,
}

/// Settings the Studio screen can show, by capture group.
pub fn shown_settings(group: &str) -> &'static [i64] {
    match group {
        "video" => &[108, 2, 3, 121, 135, 184, 183, 182, 167, 134, 156],
        "photo" => &[125, 122, 126, 147, 123, 19, 171, 172],
        _ => &[2, 111, 121, 5, 30, 32, 123, 179, 156, 157],
    }
}

pub struct Engine {
    pub config: Config,
    snap: watch::Sender<Snapshot>,
    pub frames: watch::Sender<Option<Bytes>>,
    client: Mutex<Option<Client>>,
    state: Mutex<State>,
    /// One command at a time: the camera rejects overlapping ones.
    command: Slow<()>,
    copying: Slow<()>,
    capture_pending: AtomicBool,
    stopping: AtomicBool,
}
type Res<T> = Result<T, String>;
fn say(e: CameraError) -> String { e.to_string() }
const READY: Duration = Duration::from_secs(10);

impl Engine {
    pub fn start(config: Config) -> Arc<Self> {
        let snap = Snapshot { auto_copy: true, save_dir: config.save_dir.display().to_string(), ..Default::default() };
        let e = Arc::new(Self {
            config, snap: watch::Sender::new(snap), frames: watch::Sender::new(None), client: Mutex::new(None), state: Default::default(),
            command: Slow::new(()), copying: Slow::new(()), capture_pending: AtomicBool::new(false), stopping: AtomicBool::new(false),
        });
        tokio::spawn(e.clone().run());
        e
    }
    pub fn snapshot(&self) -> Snapshot { self.snap.borrow().clone() }
    pub fn watch(&self) -> watch::Receiver<Snapshot> { self.snap.subscribe() }
    pub(crate) fn edit(&self, f: impl FnOnce(&mut Snapshot)) {
        self.snap.send_if_modified(|s| { let old = s.clone(); f(s); *s != old });
    }
    pub fn client(&self) -> Res<Client> { self.client.lock().unwrap().clone().ok_or_else(|| say(CameraError::Offline)) }

    async fn run(self: Arc<Self>) {
        while !self.stopping.load(SeqCst) {
            let found = match &self.config.camera {
                Some(url) => { let c = Client::new(url); c.info().await.ok().map(|i| (c, i)) }
                None => camera::discover().await,
            };
            if let Some((c, info)) = found {
                if self.connect(&c).await.is_ok() {
                    self.edit(|s| { s.connected = true; s.model = info.model_name; s.firmware = info.firmware_version; });
                    let video = self.config.preview.then(|| tokio::spawn(preview::run(self.clone(), c.clone())));
                    self.stay_connected(&c).await;
                    if let Some(v) = video { v.abort(); }
                }
                *self.client.lock().unwrap() = None;
                self.capture_pending.store(false, SeqCst);
                self.frames.send_replace(None);
                self.edit(|s| *s = Snapshot { auto_copy: s.auto_copy, save_dir: s.save_dir.clone(), copy: s.copy.take(), ..Default::default() });
            }
            tokio::time::sleep(self.config.poll).await;
        }
    }

    async fn connect(&self, c: &Client) -> Result<(), CameraError> {
        c.usb_control(true).await?;
        let presets = c.presets().await?;
        self.edit(|s| s.presets = presets);
        self.apply(c.state().await?);
        *self.client.lock().unwrap() = Some(c.clone());
        if !self.snapshot().recording { self.learn_labels(c).await?; }
        self.check_clock(c).await
    }

    async fn stay_connected(self: &Arc<Self>, c: &Client) {
        let (mut misses, mut ticks) = (0, 0u64);
        let alive = (3000 / self.config.poll.as_millis().max(1) as u64).max(1);
        while misses < 4 && !self.stopping.load(SeqCst) {
            tokio::time::sleep(self.config.poll).await;
            ticks += 1;
            if ticks % alive == 0 { let _ = c.keep_alive().await; }
            match c.state().await {
                Ok(s) => {
                    misses = 0;
                    let before = self.snapshot();
                    if s.recording() { self.capture_pending.store(true, SeqCst); }
                    let finished = !s.recording() && !s.busy() && self.capture_pending.swap(false, SeqCst);
                    self.apply(s);
                    if finished { self.after_capture(); }
                    // Presets can also be changed on the camera itself.
                    let now = self.snapshot();
                    if (before.preset != now.preset || before.group != now.group) && !now.recording {
                        if let Ok(_guard) = self.command.try_lock() { let _ = self.refresh(c).await; }
                    }
                }
                Err(_) => misses += 1,
            }
        }
    }

    fn apply(&self, s: State) {
        self.edit(|v| {
            v.battery = (s.stat(1) != 0).then(|| s.stat(70));
            v.hot = s.hot();
            v.busy = s.busy();
            v.recording = s.recording();
            v.record_seconds = if s.recording() { s.stat(13) } else { 0 };
            v.card = match s.stat(33) { 0 => "ok", 1 => "full", 2 => "missing", _ => "error" }.into();
            v.seconds_left = s.stat(35);
            v.photos_left = s.stat(34);
            v.preset = s.preset();
            v.group = match s.group() { 1001 => "photo", 1002 => "timelapse", _ => "video" }.into();
            v.settings = s.settings.iter().filter_map(|(k, x)| Some((k.parse().ok()?, x.as_i64()?))).collect();
        });
        *self.state.lock().unwrap() = s;
    }

    async fn learn_labels(&self, c: &Client) -> Result<(), CameraError> {
        let mut labels = HashMap::new();
        for &id in shown_settings(&self.snapshot().group) {
            let o = c.all_options(id).await?;
            if !o.is_empty() { labels.insert(id, o); }
        }
        self.edit(|s| s.labels = labels);
        Ok(())
    }
    async fn refresh(&self, c: &Client) -> Result<(), CameraError> {
        self.apply(c.wait_ready(READY).await?);
        self.learn_labels(c).await?;
        let p = c.presets().await?;
        self.edit(|s| s.presets = p);
        Ok(())
    }
    async fn check_clock(&self, c: &Client) -> Result<(), CameraError> {
        let k = c.clock().await?;
        self.edit(|s| s.clock_wrong = clock_error(&k, chrono::Local::now().naive_local()));
        Ok(())
    }

    /// The options for a setting that work with the current settings. None means unknown.
    pub async fn allowed(&self, setting: i64) -> Res<Option<Vec<i64>>> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        let s = c.wait_ready(READY).await.map_err(say)?;
        if self.snapshot().group != "video" { return Ok(None); }
        let r = c.allowed_options(setting, &s).await.map_err(say)?;
        Ok(r)
    }
    pub async fn set(&self, setting: i64, option: i64) -> Res<()> {
        if !["video", "photo", "timelapse"].iter().any(|g| shown_settings(g).contains(&setting)) { return Err("This setting cannot be changed here.".into()); }
        let c = self.client()?;
        let _g = self.command.lock().await;
        self.idle(&c).await?;
        let r = c.set(setting, option).await;
        if let Ok(s) = c.wait_ready(READY).await { self.apply(s); }
        r.map_err(say)?;
        if let Ok(p) = c.presets().await { self.edit(|s| s.presets = p); }
        Ok(())
    }
    pub async fn load_preset(&self, preset: i64) -> Res<()> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        self.idle(&c).await?;
        c.load_preset(preset).await.map_err(say)?;
        c.wait_for(READY, |s| s.preset() == preset && !s.busy()).await.map_err(say)?;
        self.refresh(&c).await.map_err(say)
    }
    async fn idle(&self, c: &Client) -> Res<()> {
        if c.state().await.map_err(say)?.recording() { return Err("Settings are locked while the camera is recording.".into()); }
        c.wait_ready(READY).await.map(drop).map_err(say)
    }

    /// Starts recording, or takes a photo in photo mode.
    pub async fn record(self: &Arc<Self>) -> Res<()> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        let s = c.state().await.map_err(say)?;
        if s.recording() { return Err("The camera is already recording.".into()); }
        if s.hot() { return Err("The camera is too hot to record. Let it cool down first.".into()); }
        match s.stat(33) {
            0 => {}
            1 => return Err("The memory card is full.".into()),
            2 => return Err("There is no memory card in the camera.".into()),
            _ => return Err("The camera cannot use its memory card.".into()),
        }
        c.wait_ready(READY).await.map_err(say)?;
        let photo = s.group() == 1001;
        c.shutter(true).await.map_err(|e| match e {
            // Seen on a real HERO12: every status says ready, yet both photo and video are refused.
            CameraError::Http(500) => "The camera refused to start. Try its own shutter button. If that fails too, turn the camera off and on, and check the memory card.".to_string(),
            e => say(e),
        })?;
        if photo {
            let s = c.wait_ready(Duration::from_secs(60)).await.map_err(say)?;
            self.apply(s);
            self.after_capture();
            return Ok(());
        }
        let s = c.wait_for(Duration::from_secs(5), State::recording).await.map_err(|_| "The camera did not start recording. Check its screen for a message.".to_string())?;
        self.capture_pending.store(true, SeqCst);
        self.apply(s);
        Ok(())
    }
    pub async fn stop(self: &Arc<Self>) -> Res<()> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        c.shutter(false).await.map_err(say)?;
        let s = c.wait_ready(Duration::from_secs(20)).await.map_err(say)?;
        self.apply(s);
        if self.capture_pending.swap(false, SeqCst) { self.after_capture(); }
        Ok(())
    }
    pub async fn highlight(&self) -> Res<()> {
        self.client()?.highlight().await.map_err(|_| "The camera did not mark a highlight.".into())
    }
    pub async fn fix_clock(&self) -> Res<()> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        let n = chrono::Local::now();
        c.set_clock(&Clock { date: n.format("%Y_%m_%d").to_string(), time: n.format("%H_%M_%S").to_string(), tzone: (n.offset().local_minus_utc() / 60) as i64, dst: 0 }).await.map_err(say)?;
        self.check_clock(&c).await.map_err(say)
    }
    pub fn set_auto_copy(&self, on: bool) { self.edit(|s| s.auto_copy = on); }
    pub fn dismiss_copy(&self) { self.edit(|s| if s.copy.as_ref().is_some_and(|c| c.done || c.error.is_some()) { s.copy = None }); }

    fn after_capture(self: &Arc<Self>) {
        if self.snapshot().auto_copy { let e = self.clone(); tokio::spawn(async move { e.copy_last().await }); }
    }
    /// Copies everything from the most recent capture.
    pub async fn copy_last(&self) {
        let Ok(c) = self.client() else { return };
        // Look the name up now: another recording could finish while an earlier copy is still running.
        let files = async {
            let last = c.last_captured().await?;
            Ok::<_, CameraError>(camera::files_for(&c.media().await?, &last.folder, &last.file))
        }.await;
        let _one = self.copying.lock().await;
        let result = match files {
            Ok(f) => copy::all(&c, &f, &self.config.save_dir, |p| self.edit(|s| s.copy = Some(p))).await,
            Err(e) => Err(say(e)),
        };
        self.edit(|s| {
            let mut c = s.copy.take().unwrap_or_default();
            match result { Ok(n) => { c.done = true; c.percent = 100; c.files = n; } Err(e) => c.error = Some(e) }
            s.copy = Some(c);
        });
    }

    /// Leaves the camera as it was found: no preview and no USB control.
    pub async fn shutdown(&self) {
        self.stopping.store(true, SeqCst);
        if let Ok(c) = self.client() {
            let _ = tokio::time::timeout(Duration::from_secs(3), async { let _ = c.preview_stop().await; let _ = c.usb_control(false).await; }).await;
        }
    }
}

/// What the camera clock reads, if it is more than two minutes off.
fn clock_error(k: &Clock, now: chrono::NaiveDateTime) -> Option<String> {
    let t = chrono::NaiveDateTime::parse_from_str(&format!("{} {}", k.date, k.time), "%Y_%m_%d %H_%M_%S").ok()?;
    ((now - t).num_seconds().abs() > 120).then(|| t.format("%Y-%m-%dT%H:%M").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use camera::id;
    #[test]
    fn notices_a_wrong_clock() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap().and_hms_opt(14, 0, 0).unwrap();
        let k = |d: &str, t: &str| Clock { date: d.into(), time: t.into(), tzone: 0, dst: 0 };
        assert_eq!(clock_error(&k("2016_01_01", "00_04_33"), now).as_deref(), Some("2016-01-01T00:04"));
        assert_eq!(clock_error(&k("2026_12_29", "13_59_10"), now), None);
        assert_eq!(clock_error(&k("garbage", ""), now), None);
    }
    #[test]
    fn video_shows_the_headline_settings() {
        for s in [id::ASPECT, id::RESOLUTION, id::FPS, id::LENS] { assert!(shown_settings("video").contains(&s)); }
    }
}
