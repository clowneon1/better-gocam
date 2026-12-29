use crate::{copy, preview, saver::Saver, store::{self, Saved, Store}, ts::Frame};
use camera::{CameraError, Client, Clock, Preset, State};
use look::{Grade, Look, Place, Table, View};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex},
    time::Duration,
};
use tokio::sync::{broadcast, watch, Mutex as Slow};

/// The Webcam tab, and the two places the Recording tab can record to: the camera's
/// memory card (`Record`) or this computer (`Computer`), which saves the webcam picture.
#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode { #[default] Webcam, Record, Computer }
impl Mode {
    /// Uses the camera's webcam picture, not its own recording.
    fn live(self) -> bool { self != Mode::Record }
}

/// What the webcam sends. Numbers from the Open GoPro spec: res 7 is 720p and 12 is 1080p.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Webcam { pub lens: i64, pub res: i64 }
/// Linear: straight lines stay straight, which suits a face at a desk best.
impl Default for Webcam { fn default() -> Self { Self { lens: 4, res: 12 } } }
impl Webcam { pub(crate) fn clean(self) -> Self { if LENSES.contains(&self.lens) && SIZES.contains(&self.res) { self } else { Self::default() } } }

/// Whether other apps can use the picture as a camera.
#[derive(Clone, PartialEq, Debug)]
pub enum Output { Off, System, /// For tests: no camera in Windows, only the shared memory with this name.
    Share(String) }

#[derive(Clone)]
pub struct Config {
    pub output: Output,
    /// The tab to open with.
    pub mode: Mode,
    /// A fixed camera address. None looks for one over USB.
    pub camera: Option<String>,
    pub save_dir: PathBuf,
    /// Where choices and added filters are kept. None keeps nothing.
    pub data_dir: Option<PathBuf>,
    pub preview_port: u16,
    pub preview: bool,
    pub poll: Duration,
    /// Whether the desktop app is around it, which adds hotkeys and starting with the computer.
    pub desktop: bool,
    /// Where to look for a newer version. None never looks.
    pub updates: Option<crate::update::Updates>,
}
impl Default for Config {
    fn default() -> Self {
        let videos = dirs::video_dir().or_else(dirs::home_dir).unwrap_or_default();
        Self { output: Output::Off, mode: Mode::Webcam, camera: None, save_dir: videos.join("GoPro"), data_dir: None, preview_port: 8556, preview: true, poll: Duration::from_millis(1000), desktop: false, updates: None }
    }
}

#[derive(Clone, Serialize, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Copy { pub name: String, pub percent: u8, pub done: bool, pub error: Option<String>, pub files: usize }

/// Everything the interface shows.
#[derive(Clone, Serialize, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// This app's own version, and the newest one once GitHub was asked.
    pub version: String,
    pub update: Option<crate::update::Update>,
    pub update_error: Option<String>,
    /// How much of the update is here, in percent.
    pub updating: Option<u8>,
    /// The installer runs. The desktop app closes now.
    pub installing: bool,
    pub mode: Mode,
    pub webcam: Webcam,
    pub look: Look,
    pub view: View,
    /// The same as numbers, for drawing.
    pub place: Place,
    /// The picture stands still, here and in other apps.
    pub frozen: bool,
    pub desktop: bool,
    /// Hotkeys that work in every app: one for each of the first nine presets, and one to freeze.
    pub hotkeys: bool,
    pub autostart: bool,
    /// Why a hotkey or starting with the computer does not work.
    pub desktop_note: String,
    /// The presets the user saved, oldest first.
    pub own_presets: Vec<store::Preset>,
    /// Whether the graphics card may do the video work.
    pub gpu: bool,
    /// Name of the graphics card, or nothing when there is none we can use.
    pub gpu_name: String,
    /// Names of the filters the user added.
    pub filters: Vec<String>,
    /// The camera for other apps: "" (not on this system), "missing" (not installed), "ready" or "used".
    pub output: String,
    pub output_error: Option<String>,
    /// Why there is no live picture, when that is known.
    pub video_error: Option<String>,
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
    /// Compressed pictures, for everyone who shows them.
    pub frames: broadcast::Sender<Arc<Frame>>,
    client: Mutex<Option<Client>>,
    state: Mutex<State>,
    /// One command at a time: the camera rejects overlapping ones.
    pub(crate) command: Slow<()>,
    saving: Mutex<Option<Saver>>,
    video: Slow<Option<tokio::task::JoinHandle<()>>>,
    copying: Slow<()>,
    capture_pending: AtomicBool,
    pub(crate) stopping: AtomicBool,
    output: Mutex<Option<std::thread::JoinHandle<()>>>,
    store: Store,
    /// None while the picture stays as the camera sent it.
    grade: Mutex<Option<Arc<Grade>>>,
    /// The user's filter that was read last.
    own: Mutex<Option<(String, Arc<Table>)>>,
    /// When GitHub last said what the newest version is.
    pub(crate) asked: Slow<Option<std::time::Instant>>,
}
type Res<T> = Result<T, String>;
fn say(e: CameraError) -> String { e.to_string() }
/// GoPro does not list the shutter command for the HERO9. What is recorded with its button is copied all the same.
fn no_shutter(e: CameraError) -> String {
    match e { CameraError::Http(404) => "This camera can only be started and stopped with its own shutter button. The app still copies the recording.".into(), e => say(e) }
}
/// Wide, Narrow, SuperView and Linear.
const LENSES: [i64; 4] = [0, 2, 3, 4];
const SIZES: [i64; 2] = [7, 12];
const READY: Duration = Duration::from_secs(10);

impl Engine {
    pub fn start(config: Config) -> Arc<Self> {
        let store = Store::new(config.data_dir.clone());
        let Saved { webcam, look, auto_copy, gpu, presets, view, hotkeys } = store.load();
        let snap = Snapshot { version: crate::update::VERSION.into(), mode: config.mode, webcam, auto_copy, view, place: view.place(), hotkeys, desktop: config.desktop, own_presets: presets, gpu, gpu_name: graphics_card(), filters: store.list(), save_dir: config.save_dir.display().to_string(), ..Default::default() };
        let e = Arc::new(Self {
            config, snap: watch::Sender::new(snap), frames: broadcast::Sender::new(90), client: Mutex::new(None), state: Default::default(),
            command: Slow::new(()), saving: Mutex::new(None), video: Slow::new(None), copying: Slow::new(()), capture_pending: AtomicBool::new(false), stopping: AtomicBool::new(false), output: Mutex::new(None),
            store, grade: Default::default(), own: Default::default(), asked: Default::default(),
        });
        // A filter file that was removed must not cost the user the rest of the look.
        if e.set_look(look.clone()).is_err() { let _ = e.set_look(Look { filter: "none".into(), ..look }); }
        #[cfg(windows)]
        if e.config.output != Output::Off { *e.output.lock().unwrap() = Some(crate::output::start(e.clone())); }
        tokio::spawn(e.clone().run());
        tokio::spawn(e.clone().remember());
        e
    }
    fn saved(&self) -> Saved { let s = self.snap.borrow(); Saved { webcam: s.webcam, look: s.look.clone(), auto_copy: s.auto_copy, gpu: s.gpu, presets: s.own_presets.clone(), view: s.view, hotkeys: s.hotkeys } }
    fn save(&self, s: &Saved) { if let Err(e) = self.store.save(s) { eprintln!("could not save the settings: {e}"); } }
    /// Saves changed choices, once things are quiet for a moment.
    async fn remember(self: Arc<Self>) {
        let (mut rx, mut last) = (self.watch(), self.saved());
        while rx.changed().await.is_ok() {
            if self.saved() == last { continue; }
            tokio::time::sleep(Duration::from_millis(400)).await;
            last = self.saved();
            self.save(&last);
        }
    }

    /// Changes the colors of the picture, for the window and for other apps.
    pub fn set_look(&self, look: Look) -> Res<()> {
        let look = look.clean();
        let own = self.filter(&look.filter)?;
        let plain = look.plain();
        let grade = (!plain || look.sharp > 0.).then(|| Arc::new(Grade::new(if plain { Look::default().table(2, None) } else { look.table(look::SIZE, own.as_deref()) }, look.sharp)));
        *self.grade.lock().unwrap() = grade;
        self.edit(|s| s.look = look);
        Ok(())
    }
    pub fn grade(&self) -> Option<Arc<Grade>> { self.grade.lock().unwrap().clone() }
    /// The table for a thumbnail of another look. Changes nothing.
    pub fn try_look(&self, look: Look) -> Res<Table> {
        let look = look.clean();
        Ok(look.table(17, self.filter(&look.filter)?.as_deref()))
    }
    fn filter(&self, name: &str) -> Res<Option<Arc<Table>>> {
        let Some(file) = name.strip_prefix("file:") else {
            return if look::FILTERS.iter().any(|f| f.0 == name) { Ok(None) } else { Err("There is no such filter.".into()) };
        };
        let mut own = self.own.lock().unwrap();
        if let Some((n, t)) = &*own { if n == file { return Ok(Some(t.clone())); } }
        let t = Arc::new(self.store.open(file)?);
        *own = Some((file.into(), t.clone()));
        Ok(Some(t))
    }
    /// Saves the current colors and lens under a name. The same name again replaces that preset.
    pub fn save_preset(&self, name: &str) -> Res<()> {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        if name.is_empty() { return Err("Give the preset a name.".into()); }
        let (now, mut full) = (self.snapshot(), false);
        let new = store::Preset { name, look: now.look, lens: now.webcam.lens, view: Some(now.view) };
        self.edit(|s| match s.own_presets.iter().position(|p| p.name.to_lowercase() == new.name.to_lowercase()) {
            Some(i) => s.own_presets[i] = new,
            None if s.own_presets.len() >= 50 => full = true,
            None => s.own_presets.push(new),
        });
        if full { Err("You have 50 presets. Delete one first.".into()) } else { Ok(()) }
    }
    /// Uses a saved preset. Another lens restarts the picture.
    pub async fn use_preset(self: &Arc<Self>, name: &str) -> Res<()> {
        let now = self.snapshot();
        let p = now.own_presets.into_iter().find(|p| p.name == name).ok_or("That preset is no longer there.")?;
        self.set_look(p.look)?;
        if let Some(v) = p.view { self.set_view(v); }
        if p.lens == now.webcam.lens { Ok(()) } else { self.set_webcam(Some(p.lens), None, None).await }
    }
    /// What a hotkey does: the saved preset with this number, starting at 0, or None to freeze and go on.
    pub async fn hotkey(self: &Arc<Self>, preset: Option<usize>) -> Res<()> {
        let Some(i) = preset else { let on = !self.frozen(); self.freeze(on); return Ok(()) };
        let name = self.snap.borrow().own_presets.get(i).map(|p| p.name.clone());
        match name { Some(n) => self.use_preset(&n).await, None => Ok(()) }
    }
    /// Zooms, moves, turns or mirrors the picture, for the window and for other apps.
    pub fn set_view(&self, v: View) -> Place {
        let v = v.clean();
        self.edit(|s| { s.view = v; s.place = v.place(); });
        v.place()
    }
    pub fn place(&self) -> Place { self.snap.borrow().place }
    pub fn freeze(&self, on: bool) { self.edit(|s| s.frozen = on); }
    pub fn frozen(&self) -> bool { self.snap.borrow().frozen }
    pub fn set_hotkeys(&self, on: bool) { self.edit(|s| s.hotkeys = on); }
    pub fn set_autostart(&self, on: bool) { self.edit(|s| s.autostart = on); }
    pub fn set_desktop_note(&self, note: String) { self.edit(|s| s.desktop_note = note); }
    pub fn delete_preset(&self, name: &str) { self.edit(|s| s.own_presets.retain(|p| p.name != name)); }
    /// Keeps a copy of a .cube file and uses it.
    pub fn add_filter(&self, file: &str, text: &str) -> Res<()> {
        let name = self.store.add(file, text)?;
        self.edit(|s| s.filters = self.store.list());
        self.set_look(Look { filter: format!("file:{name}"), mix: 1., ..self.snapshot().look })
    }
    /// Deletes a filter the user added. The picture and the presets that used it go on without a filter.
    pub fn remove_filter(&self, name: &str) -> Res<()> {
        self.store.remove(name)?;
        *self.own.lock().unwrap() = None; // another file may get this name later
        let (gone, list) = (format!("file:{name}"), self.store.list());
        self.edit(|s| {
            s.filters = list;
            for p in &mut s.own_presets { if p.look.filter == gone { p.look.filter = "none".into(); } }
        });
        let look = self.snapshot().look;
        if look.filter == gone { self.set_look(Look { filter: "none".into(), ..look })?; }
        Ok(())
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
                let c = c.for_model(&info);
                if self.connect(&c).await.is_ok() {
                    self.edit(|s| { s.connected = true; s.model = info.model_name; s.firmware = info.firmware_version; });
                    self.start_video(&c).await;
                    self.stay_connected(&c).await;
                    self.stop_video().await;
                    self.finish_local().await;
                }
                *self.client.lock().unwrap() = None;
                self.capture_pending.store(false, SeqCst);
                self.edit(|s| *s = Snapshot { version: std::mem::take(&mut s.version), update: s.update.take(), update_error: s.update_error.take(), updating: s.updating, installing: s.installing, mode: s.mode, webcam: s.webcam, look: s.look.clone(), view: s.view, place: s.place, frozen: s.frozen, desktop: s.desktop, hotkeys: s.hotkeys, autostart: s.autostart, desktop_note: std::mem::take(&mut s.desktop_note), own_presets: std::mem::take(&mut s.own_presets), gpu: s.gpu, gpu_name: std::mem::take(&mut s.gpu_name), filters: std::mem::take(&mut s.filters), auto_copy: s.auto_copy, save_dir: s.save_dir.clone(), copy: s.copy.take(), output: std::mem::take(&mut s.output), output_error: s.output_error.take(), ..Default::default() });
            }
            tokio::time::sleep(self.config.poll).await;
        }
    }

    async fn connect(&self, c: &Client) -> Result<(), CameraError> {
        // A webcam left running, by a crash or another app, would block everything below.
        if c.webcam_running().await.unwrap_or(false) { c.webcam_exit().await?; }
        c.usb_control(true).await?;
        let first = c.state().await?;
        // Never interrupt a recording that is already running.
        if first.recording() { self.edit(|s| s.mode = Mode::Record); }
        let presets = c.presets().await?;
        self.edit(|s| s.presets = presets);
        self.apply(first);
        *self.client.lock().unwrap() = Some(c.clone());
        if !self.snapshot().recording { self.learn_labels(c).await?; }
        // The HERO9 and HERO10 have no clock commands.
        match self.check_clock(c).await { Err(CameraError::Http(_)) if c.older() => {} r => r? }
        if self.mode().live() { c.usb_control(false).await?; }
        Ok(())
    }

    fn mode(&self) -> Mode { self.snap.borrow().mode }
    fn only_recording_tab(&self) -> Res<()> {
        if self.mode() == Mode::Record { Ok(()) } else { Err("Open the Recording tab and choose the memory card first.".into()) }
    }
    async fn start_video(self: &Arc<Self>, c: &Client) {
        if self.config.preview { *self.video.lock().await = Some(tokio::spawn(preview::run(self.clone(), c.clone()))); }
    }
    /// Ends the live picture and waits until its port is free again.
    async fn stop_video(&self) {
        if let Some(v) = self.video.lock().await.take() { v.abort(); let _ = v.await; }
        self.edit(|s| { s.preview_live = false; s.video_error = None; });
    }

    /// Switches tabs, and the camera with them.
    pub async fn set_mode(self: &Arc<Self>, mode: Mode) -> Res<()> {
        let c = self.client()?;
        let _g = self.command.lock().await;
        if mode == self.mode() { return Ok(()); }
        if self.is_saving() || (self.mode() == Mode::Record && c.state().await.map_err(say)?.recording()) { return Err("Stop recording first.".into()); }
        if mode.live() && self.mode().live() { self.edit(|s| s.mode = mode); return Ok(()); } // the same picture
        self.stop_video().await;
        let r = async {
            match mode {
                Mode::Webcam | Mode::Computer => { c.preview_stop().await?; c.usb_control(false).await?; }
                Mode::Record => { c.webcam_exit().await?; c.usb_control(true).await?; self.refresh(&c).await?; }
            }
            Ok::<_, CameraError>(())
        }.await;
        if r.is_ok() { self.edit(|s| s.mode = mode); } else { let _ = c.usb_control(self.mode() == Mode::Record).await; }
        self.start_video(&c).await;
        r.map_err(say)
    }

    /// Changes the webcam's lens, size or light flicker setting. The picture restarts with it.
    pub async fn set_webcam(self: &Arc<Self>, lens: Option<i64>, res: Option<i64>, hz: Option<i64>) -> Res<()> {
        let fine = |v: Option<i64>, ok: &[i64]| v.is_none_or(|v| ok.contains(&v));
        if !fine(lens, &LENSES) || !fine(res, &SIZES) || !fine(hz, &[2, 3]) { return Err("The webcam does not have that option.".into()); }
        let c = self.client()?;
        let _g = self.command.lock().await;
        if !self.mode().live() { return Err("Open the Webcam tab first.".into()); }
        if self.is_saving() { return Err("Stop recording first.".into()); }
        self.stop_video().await;
        let r = async {
            let Some(hz) = hz else { return c.webcam_stop().await };
            // The camera only takes settings outside webcam mode and under USB control.
            c.webcam_exit().await?;
            c.usb_control(true).await?;
            c.wait_ready(READY).await?;
            let r = c.set(camera::id::ANTI_FLICKER, hz).await;
            self.apply(c.wait_ready(READY).await?);
            r
        }.await;
        if hz.is_some() { let _ = c.usb_control(false).await; }
        if r.is_ok() { self.edit(|s| { s.webcam.lens = lens.unwrap_or(s.webcam.lens); s.webcam.res = res.unwrap_or(s.webcam.res); }); }
        self.start_video(&c).await;
        r.map_err(say)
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
                    if self.mode() == Mode::Record && s.recording() { self.capture_pending.store(true, SeqCst); }
                    let finished = !s.recording() && !s.busy() && self.capture_pending.swap(false, SeqCst);
                    self.apply(s);
                    if finished { self.after_capture(); }
                    // Presets can also be changed on the camera itself.
                    let now = self.snapshot();
                    if (before.preset != now.preset || before.group != now.group) && !now.recording && now.mode == Mode::Record {
                        if let Ok(_guard) = self.command.try_lock() { if self.mode() == Mode::Record { let _ = self.refresh(c).await; } }
                    }
                }
                // Arriving pictures also prove the camera is there.
                Err(_) if self.mode().live() && self.snapshot().preview_live => misses = 0,
                Err(_) => misses += 1,
            }
        }
    }

    fn apply(&self, s: State) {
        let saving = self.saving.lock().unwrap().as_ref().map(|r| r.since.elapsed().as_secs() as i64);
        self.edit(|v| {
            v.battery = (s.stat(1) != 0).then(|| s.stat(70));
            v.hot = s.hot();
            v.busy = s.busy();
            let on_card = (v.mode == Mode::Record && s.recording()).then(|| s.stat(13)); // a running webcam is not a recording
            v.recording = on_card.or(saving).is_some();
            v.record_seconds = on_card.or(saving).unwrap_or(0);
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
        self.only_recording_tab()?;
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
        self.only_recording_tab()?;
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
        self.only_recording_tab()?;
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
        if self.mode() == Mode::Computer { return self.record_here().await; }
        self.only_recording_tab()?;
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
            e => no_shutter(e),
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
        if self.is_saving() { self.finish_local().await; return Ok(()); }
        let c = self.client()?;
        let _g = self.command.lock().await;
        c.shutter(false).await.map_err(no_shutter)?;
        let s = c.wait_ready(Duration::from_secs(20)).await.map_err(say)?;
        self.apply(s);
        if self.capture_pending.swap(false, SeqCst) { self.after_capture(); }
        Ok(())
    }
    async fn record_here(&self) -> Res<()> {
        if self.is_saving() { return Err("Already recording.".into()); }
        if !self.snapshot().preview_live { return Err("Wait for the live picture, then record.".into()); }
        let r = Saver::start(&self.config.save_dir).await?;
        *self.saving.lock().unwrap() = Some(r);
        self.edit(|s| { s.recording = true; s.record_seconds = 0; s.copy = None; });
        Ok(())
    }
    fn is_saving(&self) -> bool { self.saving.lock().unwrap().is_some() }
    /// Someone is watching, or the picture is being recorded.
    pub(crate) fn needs_video(&self) -> bool { self.frames.receiver_count() > 0 || self.is_saving() }
    /// False when a recording can no longer be written.
    pub(crate) fn save_packet(&self, p: &[u8]) -> bool { self.saving.lock().unwrap().as_ref().is_none_or(|r| r.add(p)) }
    /// Ends a recording on this computer, if there is one, and reports the file.
    pub(crate) async fn finish_local(&self) {
        let Some(r) = self.saving.lock().unwrap().take() else { return };
        let r = r.finish().await;
        self.edit(|s| {
            s.recording = false;
            s.record_seconds = 0;
            s.copy = Some(match r {
                Ok(p) => Copy { name: p.file_name().unwrap_or_default().to_string_lossy().into(), percent: 100, done: true, files: 1, ..Default::default() },
                Err(e) => Copy { error: Some(e), ..Default::default() }, // no files: nothing to try again
            });
        });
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
    pub fn set_gpu(&self, on: bool) { self.edit(|s| s.gpu = on); }
    pub fn gpu(&self) -> bool { self.snap.borrow().gpu }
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

    /// Leaves the camera as it was found: no live picture and no USB control.
    pub async fn shutdown(&self) {
        let camera = self.client(); // the main loop forgets it once it sees that the app is stopping
        self.stopping.store(true, SeqCst);
        self.save(&self.saved());
        let output = self.output.lock().unwrap().take();
        if let Some(t) = output { let _ = tokio::time::timeout(Duration::from_secs(3), tokio::task::spawn_blocking(move || t.join())).await; }
        // A long recording may take a while to repack. If time runs out, the .ts file remains.
        let _ = tokio::time::timeout(Duration::from_secs(60), self.finish_local()).await;
        if let Ok(c) = camera {
            let _ = tokio::time::timeout(Duration::from_secs(3), async {
                self.stop_video().await;
                let _ = match self.mode() { Mode::Webcam | Mode::Computer => c.webcam_exit().await, Mode::Record => c.preview_stop().await };
                let _ = c.usb_control(false).await; }).await;
        }
    }
}

#[cfg(windows)]
fn graphics_card() -> String { vcam::decode::graphics_card().unwrap_or_default() }
#[cfg(not(windows))]
fn graphics_card() -> String { String::new() }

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
