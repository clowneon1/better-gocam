//! A simulated HERO12 Black. It replays real responses and copies the behaviour seen on the real camera:
//! busy after changes, 403 with the allowed options, and settings locked while recording.

use axum::{
    body::Body,
    extract::{ConnectInfo, Path, Query, State as Ax},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    net::SocketAddr,
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

macro_rules! real { ($f:literal) => { include_str!(concat!("../../../fixtures/hero12/", $f)) } }
fn parse(s: &str) -> Value { serde_json::from_str(s).expect("fixture") }

#[derive(Default, Clone, Debug)]
pub struct Faults {
    /// Answers nothing useful, like an unplugged camera.
    pub offline: bool,
    pub hot: bool,
    pub no_card: bool,
    /// Cuts this many downloads halfway through.
    pub cut_downloads: u32,
    /// Accepts the shutter command but never starts recording.
    pub ignore_shutter: bool,
    /// Refuses photo and video with error 500 while every status says ready.
    pub refuse_shutter: bool,
    /// Acts as an older model: 9, 10 or 11. Follows GoPro's list of commands, not a real camera.
    pub older: u32,
    /// Together with `older: 11`: the HERO11 Black Mini, which cannot be told a port.
    pub mini: bool,
    /// Refuses to start the webcam.
    pub refuse_webcam: bool,
}

/// The running picture. Ending it closes FFmpeg's output too: FFmpeg can be a launcher (Chocolatey), and killing that
/// leaves the real program sending.
struct Video { _ffmpeg: tokio::process::Child, sender: tokio::task::AbortHandle }
impl Drop for Video { fn drop(&mut self) { self.sender.abort() } }

pub struct Inner {
    pub state: Value,
    pub presets: Value,
    pub media: Value,
    pub last: Value,
    pub clock: Value,
    pub faults: Faults,
    pub calls: Vec<String>,
    pub usb: bool,
    pub highlights: u32,
    busy_until: Instant,
    rec_since: Option<Instant>,
    next: u32,
    /// The running webcam: size and lens.
    pub webcam: Option<(i64, i64)>,
    preview: Option<Video>,
}
impl Inner {
    fn new() -> Self {
        Self {
            state: parse(real!("state.json")), presets: parse(real!("presets.json")), media: parse(real!("media.json")),
            last: parse(real!("last.json")), clock: parse(real!("date.json")), faults: Faults::default(), calls: vec![], usb: false,
            highlights: 0, busy_until: Instant::now(), rec_since: None, next: 1984, webcam: None, preview: None,
        }
    }
    pub fn setting(&self, id: i64) -> i64 { self.state["settings"][id.to_string()].as_i64().unwrap_or(-1) }
    pub fn put(&mut self, id: i64, v: i64) { self.state["settings"][id.to_string()] = json!(v); }
    /// Everything a pulled cable ends at once.
    pub fn unplug(&mut self) { self.webcam = None; self.preview = None; self.usb = false; }
    pub fn recording(&self) -> bool { self.rec_since.is_some() }
    fn touch(&mut self) { self.busy_until = Instant::now() + Duration::from_millis(60); }

    fn allowed(&self, id: i64) -> Option<Vec<i64>> {
        let (aspect, res, hz) = (self.setting(108), self.setting(2), self.setting(134));
        let hz50 = |v: Vec<i64>| if hz == 3 { v } else { v.iter().map(|f| match f { 13 => 0, 2 => 1, 6 => 5, 9 => 8, x => *x }).collect() };
        match id {
            2 => Some(match aspect { 1 => vec![100, 1, 4, 9], 3 => vec![107, 108], 0 => vec![18, 111], _ => vec![109, 110] }),
            3 => Some(hz50(match res { 100 => vec![6, 9, 10], 1 => vec![2, 6, 9, 10], 4 | 9 => vec![13, 2, 6, 9, 10], 107 => vec![9, 10], _ => vec![6, 9, 10] })),
            121 => Some(if aspect == 1 { vec![0, 3, 4, 8, 10, 9] } else { vec![0] }),
            _ => None,
        }
    }
    fn options(&self, id: i64) -> Vec<(i64, String)> {
        let all = parse(real!("settings.json"));
        let mut v: Vec<_> = all[id.to_string()][1].as_object().map(|o| o.iter().map(|(k, n)| (k.parse().unwrap(), n.as_str().unwrap().to_string())).collect()).unwrap_or_default();
        v.sort();
        v.reverse(); // the real camera lists most settings from last to first
        v
    }
    fn settle(&mut self) {
        for id in [2, 3, 121] {
            let a = self.allowed(id).unwrap();
            if !a.contains(&self.setting(id)) { self.put(id, a[0]); }
        }
    }
    fn finish(&mut self) {
        self.rec_since = None;
        let name = format!("GX01{:04}.MP4", self.next);
        self.next += 1;
        self.media["media"][0]["fs"].as_array_mut().unwrap().push(json!({"n": name, "cre": "1786744454", "mod": "1786744454", "s": SIZE.to_string()}));
        self.last = json!({"folder": "100GOPRO", "file": name});
        self.touch();
    }
}
/// Settings GoPro lists from the HERO12 on.
const NEWER: [i64; 13] = [108, 171, 172, 182, 183, 184, 186, 187, 189, 190, 191, 192, 193];
/// Size of every simulated file.
pub const SIZE: usize = 3_000_000;
pub fn file_bytes() -> Vec<u8> { (0..SIZE).map(|i| (i * 7 + i / 251) as u8).collect() }

type Shared = Arc<Mutex<Inner>>;
type Q = Query<HashMap<String, String>>;

pub struct Sim { pub addr: SocketAddr, pub cam: Shared, task: tokio::task::JoinHandle<()> }
impl Sim {
    pub async fn start() -> Self { Self::on(0).await }
    pub async fn on(port: u16) -> Self {
        let cam: Shared = Arc::new(Mutex::new(Inner::new()));
        let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.expect("bind simulated camera");
        let addr = l.local_addr().unwrap();
        let app = router(cam.clone());
        let task = tokio::spawn(async move { axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        Self { addr, cam, task }
    }
    pub fn url(&self) -> String { format!("http://{}", self.addr) }
    pub fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T { f(&mut self.cam.lock().unwrap()) }
}
impl Drop for Sim { fn drop(&mut self) { self.task.abort() } }

fn ok() -> Response { Json(json!({})).into_response() }

fn router(cam: Shared) -> Router {
    Router::new()
        .route("/gopro/camera/info", get(|| async { Json(parse(real!("info.json"))) }))
        .route("/gopro/camera/state", get(state))
        .route("/gopro/camera/keep_alive", get(ok_only))
        .route("/gopro/camera/setting", get(setting))
        .route("/gopro/camera/shutter/{mode}", get(shutter))
        .route("/gopro/camera/presets/get", get(|Ax(c): Ax<Shared>| async move { Json(c.lock().unwrap().presets.clone()) }))
        .route("/gopro/camera/presets/load", get(load_preset))
        .route("/gopro/camera/get_date_time", get(|Ax(c): Ax<Shared>| async move { Json(c.lock().unwrap().clock.clone()) }))
        .route("/gopro/camera/set_date_time", get(set_clock))
        .route("/gopro/camera/control/wired_usb", get(|Ax(c): Ax<Shared>, Query(q): Q| async move { c.lock().unwrap().usb = q.get("p").is_some_and(|p| p == "1"); ok() }))
        .route("/gopro/camera/stream/start", get(preview))
        .route("/gopro/camera/stream/stop", get(|Ax(c): Ax<Shared>| async move { c.lock().unwrap().preview = None; ok() }))
        .route("/gopro/webcam/start", get(webcam_start))
        .route("/gopro/webcam/stop", get(webcam_stop))
        .route("/gopro/webcam/exit", get(webcam_stop))
        .route("/gopro/webcam/status", get(|Ax(c): Ax<Shared>| async move { Json(json!({"status": if c.lock().unwrap().webcam.is_some() { 2 } else { 1 }, "error": 0})) }))
        .route("/gopro/media/list", get(|Ax(c): Ax<Shared>| async move { Json(c.lock().unwrap().media.clone()) }))
        .route("/gopro/media/last_captured", get(|Ax(c): Ax<Shared>| async move { Json(c.lock().unwrap().last.clone()) }))
        .route("/gopro/media/hilight/moment", get(highlight))
        .route("/videos/DCIM/{dir}/{file}", get(download))
        .route("/sim/fault", get(fault))
        .layer(axum::middleware::from_fn_with_state(cam.clone(), gate))
        .with_state(cam)
}
async fn ok_only() -> Response { ok() }

/// Logs calls and applies the "unplugged" fault. The /sim paths always work.
async fn gate(Ax(c): Ax<Shared>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let path = req.uri().to_string();
    if !path.starts_with("/sim") {
        let mut c = c.lock().unwrap();
        if c.faults.offline { return StatusCode::SERVICE_UNAVAILABLE.into_response(); }
        let has = |p: &str| path.starts_with(p);
        let missing = match c.faults.older {
            0 => false,
            n => has("/gopro/camera/info") || has("/gopro/media/last_captured") || n < 11 && (has("/gopro/camera/get_date") || has("/gopro/camera/set_date"))
                || n < 10 && (has("/gopro/camera/control") || has("/gopro/camera/shutter") || has("/gopro/media/hilight")),
        };
        c.calls.push(path);
        if missing { return StatusCode::NOT_FOUND.into_response(); }
    }
    next.run(req).await
}

/// Lets interface tests cause faults: /sim/fault?offline=1&hot=0&no_card=1&reset=1
async fn fault(Ax(c): Ax<Shared>, Query(q): Q) -> Response {
    let mut c = c.lock().unwrap();
    if q.contains_key("reset") { *c = Inner::new(); }
    let on = |k: &str, v: &mut bool| if let Some(x) = q.get(k) { *v = x == "1" };
    on("offline", &mut c.faults.offline);
    if c.faults.offline { c.unplug(); }
    on("hot", &mut c.faults.hot);
    on("no_card", &mut c.faults.no_card);
    on("refuse_shutter", &mut c.faults.refuse_shutter);
    on("refuse_webcam", &mut c.faults.refuse_webcam);
    on("mini", &mut c.faults.mini);
    if let Some(n) = q.get("older") { c.faults.older = n.parse().unwrap_or(0); }
    ok()
}

async fn state(Ax(c): Ax<Shared>) -> Response {
    let c = c.lock().unwrap();
    let mut s = c.state.clone();
    let st = &mut s["status"];
    st["8"] = json!((Instant::now() < c.busy_until) as u8);
    st["10"] = json!(c.recording() as u8);
    st["13"] = json!(c.rec_since.map_or(0, |t| t.elapsed().as_secs()));
    st["6"] = json!(c.faults.hot as u8);
    st["116"] = json!(c.usb as u8);
    if c.faults.no_card { st["33"] = json!(2); }
    if c.faults.older > 0 { s["settings"].as_object_mut().unwrap().retain(|k, _| !NEWER.contains(&k.parse().unwrap_or(0))); }
    Json(s).into_response()
}

async fn setting(Ax(c): Ax<Shared>, Query(q): Q) -> Response {
    let mut c = c.lock().unwrap();
    let n = |k| q.get(k).and_then(|v: &String| v.parse::<i64>().ok());
    let (Some(id), Some(opt)) = (n("setting"), n("option")) else { return StatusCode::BAD_REQUEST.into_response() };
    let all = if c.faults.older > 0 && NEWER.contains(&id) { vec![] } else { c.options(id) };
    let list = |ids: Option<&Vec<i64>>| -> Vec<Value> { all.iter().filter(|(i, _)| ids.is_none_or(|a| a.contains(i))).map(|(i, n)| json!({"display_name": n, "id": i})).collect() };
    let reject = |v: Value| (StatusCode::FORBIDDEN, Json(v)).into_response();
    if all.is_empty() { return reject(json!({"error": 2, "setting_id": id, "option_id": opt})); }
    if !all.iter().any(|(i, _)| *i == opt) {
        return reject(json!({"error": 4, "option_id": opt, "setting_id": id, "supported_options": list(None)}));
    }
    if c.recording() || c.webcam.is_some() { return StatusCode::INTERNAL_SERVER_ERROR.into_response(); }
    if let Some(a) = c.allowed(id) {
        if !a.contains(&opt) { return reject(json!({"error": 3, "option_id": opt, "setting_id": id, "available_options": list(Some(&a))})); }
    }
    c.put(id, opt);
    c.settle();
    c.touch();
    ok()
}

async fn shutter(Ax(c): Ax<Shared>, Path(mode): Path<String>) -> Response {
    let mut c = c.lock().unwrap();
    if c.faults.hot || c.faults.no_card || c.webcam.is_some() || (c.faults.refuse_shutter && mode == "start") { return StatusCode::INTERNAL_SERVER_ERROR.into_response(); }
    match mode.as_str() {
        "start" if c.faults.ignore_shutter => {}
        "start" if c.state["status"]["96"] == 1001 => c.finish(),
        "start" => c.rec_since = Some(Instant::now()),
        _ if c.recording() => c.finish(),
        _ => {}
    }
    ok()
}

async fn load_preset(Ax(c): Ax<Shared>, Query(q): Q) -> Response {
    let mut c = c.lock().unwrap();
    let id: i64 = q.get("id").and_then(|v| v.parse().ok()).unwrap_or(-1);
    let found = c.presets["presetGroupArray"].as_array().unwrap().iter().enumerate().find_map(|(g, v)| {
        v["presetArray"].as_array().unwrap().iter().find(|p| p["id"] == id).map(|p| (g, p.clone()))
    });
    let Some((g, p)) = found else { return StatusCode::INTERNAL_SERVER_ERROR.into_response() };
    for s in p["settingArray"].as_array().unwrap() { c.put(s["id"].as_i64().unwrap(), s["value"].as_i64().unwrap()); }
    c.state["status"]["97"] = json!(id);
    c.state["status"]["96"] = json!(1000 + g);
    c.touch();
    ok()
}

async fn set_clock(Ax(c): Ax<Shared>, Query(q): Q) -> Response {
    c.lock().unwrap().clock = json!({"date": q["date"], "time": q["time"], "tzone": q["tzone"].parse::<i64>().unwrap_or(0), "dst": 0});
    ok()
}

async fn highlight(Ax(c): Ax<Shared>) -> Response {
    let mut c = c.lock().unwrap();
    if !c.recording() { return StatusCode::INTERNAL_SERVER_ERROR.into_response(); }
    c.highlights += 1;
    ok()
}

async fn download(Ax(c): Ax<Shared>, h: HeaderMap) -> Response {
    let from: usize = h.get(header::RANGE).and_then(|v| v.to_str().ok()?.strip_prefix("bytes=")?.strip_suffix('-')?.parse().ok()).unwrap_or(0);
    let data = file_bytes().split_off(from.min(SIZE));
    let cut = { let mut c = c.lock().unwrap(); let cut = c.faults.cut_downloads > 0; c.faults.cut_downloads -= cut as u32; cut };
    let r = Response::builder().status(if from > 0 { 206 } else { 200 }).header(header::CONTENT_LENGTH, data.len());
    if !cut { return r.body(Body::from(data)).unwrap(); }
    // Promise the full length, send half, then break the connection.
    let half = data[..data.len() / 2].to_vec();
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(2);
    tokio::spawn(async move { let _ = tx.send(Ok(half)).await; tokio::time::sleep(Duration::from_millis(50)).await; let _ = tx.send(Err(std::io::Error::other("cut"))).await; });
    r.body(Body::from_stream(Chan(rx))).unwrap()
}
struct Chan(tokio::sync::mpsc::Receiver<Result<Vec<u8>, std::io::Error>>);
impl futures_core::Stream for Chan {
    type Item = Result<Vec<u8>, std::io::Error>;
    fn poll_next(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> { self.0.poll_recv(cx) }
}

/// Follows the real camera: only 720p and 1080p, four lenses, and not while USB control is on.
async fn webcam_start(Ax(c): Ax<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Query(q): Q) -> Response {
    let n = |k: &str| q.get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(-1);
    let (res, lens) = (n("res"), n("fov"));
    let no = |e: i64| (StatusCode::BAD_REQUEST, Json(json!({"status": 1, "error": e}))).into_response();
    {
        let mut c = c.lock().unwrap();
        if c.faults.older > 0 && q.contains_key("protocol") || (c.faults.mini || matches!(c.faults.older, 9 | 10)) && q.contains_key("port") { return no(6); }
        if ![7, 12].contains(&res) || ![0, 2, 3, 4].contains(&lens) { return no(6); }
        if c.usb || c.recording() || c.faults.refuse_webcam { return no(7); }
        c.webcam = Some((res, lens));
        c.put(43, lens);
    }
    // Small pictures keep the tests quick; 720p is still smaller than 1080p.
    send_video(&c, peer, &q, if res == 7 { "640x360" } else { "960x540" })
}
async fn webcam_stop(Ax(c): Ax<Shared>) -> Response {
    let mut c = c.lock().unwrap();
    c.webcam = None;
    c.preview = None;
    ok()
}

async fn preview(Ax(c): Ax<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, Query(q): Q) -> Response { send_video(&c, peer, &q, "960x540") }

/// Sends a moving test picture as H.264 in MPEG-TS over UDP, like the real camera: full range, BT.709.
fn send_video(c: &Shared, peer: SocketAddr, q: &HashMap<String, String>, size: &str) -> Response {
    let port: u16 = q.get("port").and_then(|p| p.parse().ok()).unwrap_or(8554);
    let mut cmd = tokio::process::Command::new(std::env::var("FFMPEG").unwrap_or_else(|_| "ffmpeg".into()));
    cmd.args(["-loglevel", "error", "-re", "-f", "lavfi", "-i", &format!("testsrc2=size={size}:rate=25"), "-f", "lavfi", "-i", "sine=frequency=330:sample_rate=48000", "-vf", "scale=out_range=pc:out_color_matrix=bt709", "-color_range", "pc", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-c:a", "aac", "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-g", "12", "-pix_fmt", "yuvj420p", "-f", "mpegts"])
        .arg("pipe:1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else { return StatusCode::INTERNAL_SERVER_ERROR.into_response() };
    // The packets go through this process, so FFmpeg stops with it even if it is killed.
    let mut video = child.stdout.take().unwrap();
    let sender = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let Ok(s) = tokio::net::UdpSocket::bind("0.0.0.0:0").await else { return };
        let mut packet = [0u8; 1316];
        while video.read_exact(&mut packet).await.is_ok() { let _ = s.send_to(&packet, (peer.ip(), port)).await; }
    }).abort_handle();
    c.lock().unwrap().preview = Some(Video { _ffmpeg: child, sender });
    ok()
}
