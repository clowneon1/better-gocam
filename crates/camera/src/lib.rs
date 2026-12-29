//! Client for the official Open GoPro HTTP API (https://gopro.github.io/OpenGoPro/http).
//! Every request goes through [`ALLOWED`], so firmware update and delete commands cannot be sent.

mod media;
mod types;
pub use media::{files_for, newest, FileRef};
pub use types::*;

use std::{fmt, net::Ipv4Addr, time::Duration};

/// The only camera paths this app may call.
pub const ALLOWED: &[&str] = &[
    "/gopro/camera/info",
    "/gopro/camera/state",
    "/gopro/camera/keep_alive",
    "/gopro/camera/setting",
    "/gopro/camera/shutter/start",
    "/gopro/camera/shutter/stop",
    "/gopro/camera/presets/get",
    "/gopro/camera/presets/load",
    "/gopro/camera/get_date_time",
    "/gopro/camera/set_date_time",
    "/gopro/camera/stream/start",
    "/gopro/camera/stream/stop",
    "/gopro/camera/control/wired_usb",
    "/gopro/media/list",
    "/gopro/media/last_captured",
    "/gopro/media/hilight/moment",
    "/gopro/webcam/start",
    "/gopro/webcam/stop",
    "/gopro/webcam/exit",
    "/gopro/webcam/status",
];
const DOWNLOADS: &str = "/videos/DCIM/";

/// An option number no setting uses. The camera rejects it and lists what exists.
const NO_SUCH_OPTION: i64 = 250;

#[derive(Debug, Clone, PartialEq)]
pub enum CameraError {
    Offline,
    Timeout,
    Forbidden(String),
    /// `options` holds what the camera says it would accept instead.
    Rejected { code: i64, options: Vec<Choice> },
    /// The webcam reported this error number.
    Webcam(i64),
    Http(u16),
    BadReply(String),
}
impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Offline => write!(f, "The camera is not connected."),
            Self::Timeout => write!(f, "The camera did not answer in time."),
            Self::Forbidden(p) => write!(f, "Blocked a command this app never sends: {p}"),
            Self::Rejected { options, .. } if options.is_empty() => write!(f, "The camera does not allow that right now."),
            Self::Rejected { options, .. } => {
                let names: Vec<_> = options.iter().map(|o| o.name.as_str()).collect();
                write!(f, "The camera does not allow that right now. It allows: {}.", names.join(", "))
            }
            Self::Webcam(c) => write!(f, "The camera did not start its webcam picture (webcam error {c})."),
            Self::Http(c) => write!(f, "The camera refused the request (error {c})."),
            Self::BadReply(_) => write!(f, "The camera sent a reply this app does not understand."),
        }
    }
}
impl std::error::Error for CameraError {}
impl From<reqwest::Error> for CameraError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() { Self::Offline } else if e.is_timeout() { Self::Timeout } else if e.is_decode() { Self::BadReply(e.to_string()) } else { Self::Offline }
    }
}
pub type Result<T> = std::result::Result<T, CameraError>;

#[derive(Clone, Debug)]
pub struct Client {
    base: String,
    http: reqwest::Client,
    older: bool,
}
/// Where cameras up to the HERO11 send their webcam picture. Most of them cannot be told another port.
pub const OLD_PORT: u16 = 8554;

impl Client {
    /// `base` is like `http://172.27.189.51:8080`.
    pub fn new(base: &str) -> Self {
        let http = reqwest::Client::builder().no_proxy().connect_timeout(Duration::from_secs(2)).build().expect("http client");
        Self { base: base.trim_end_matches('/').into(), http, older: false }
    }
    pub fn base(&self) -> &str {
        &self.base
    }
    pub fn host(&self) -> &str {
        self.base.trim_start_matches("http://").split(':').next().unwrap_or_default()
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<reqwest::Response> {
        if !ALLOWED.contains(&path) {
            return Err(CameraError::Forbidden(path.into()));
        }
        Ok(self.http.get(format!("{}{path}", self.base)).query(query).timeout(Duration::from_secs(6)).send().await?)
    }
    async fn json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let r = self.get(path, &[]).await?;
        if !r.status().is_success() {
            return Err(CameraError::Http(r.status().as_u16()));
        }
        let text = r.text().await?;
        serde_json::from_str(&text).map_err(|e| CameraError::BadReply(format!("{path}: {e}")))
    }
    async fn act(&self, path: &str, query: &[(&str, String)]) -> Result<()> {
        let r = self.get(path, query).await?;
        if r.status().is_success() { Ok(()) } else { Err(CameraError::Http(r.status().as_u16())) }
    }

    /// Speaks to the camera the way its model needs.
    pub fn for_model(mut self, i: &Info) -> Self { self.older = i.older(); self }
    pub fn older(&self) -> bool { self.older }
    /// GoPro lists this command from the HERO12 on. An older camera is recognized by its state.
    pub async fn info(&self) -> Result<Info> {
        match self.json("/gopro/camera/info").await {
            Err(CameraError::Http(_) | CameraError::BadReply(_)) => self.state().await.map(|_| Info { model_name: "GoPro".into(), firmware_version: String::new() }),
            r => r,
        }
    }
    pub async fn state(&self) -> Result<State> { self.json("/gopro/camera/state").await }
    pub async fn presets(&self) -> Result<Vec<Preset>> {
        Ok(self.json::<PresetFile>("/gopro/camera/presets/get").await?.flatten())
    }
    pub async fn media(&self) -> Result<MediaList> { self.json("/gopro/media/list").await }
    pub async fn last_captured(&self) -> Result<LastCaptured> {
        if !self.older { return self.json("/gopro/media/last_captured").await; }
        newest(&self.media().await?).ok_or_else(|| CameraError::BadReply("no files".into()))
    }
    pub async fn clock(&self) -> Result<Clock> { self.json("/gopro/camera/get_date_time").await }
    pub async fn set_clock(&self, c: &Clock) -> Result<()> {
        self.act("/gopro/camera/set_date_time", &[("date", c.date.clone()), ("time", c.time.clone()), ("tzone", c.tzone.to_string()), ("dst", c.dst.to_string())]).await
    }
    pub async fn keep_alive(&self) -> Result<()> { self.act("/gopro/camera/keep_alive", &[]).await }
    pub async fn usb_control(&self, on: bool) -> Result<()> {
        match self.act("/gopro/camera/control/wired_usb", &[("p", (on as u8).to_string())]).await {
            Err(CameraError::Http(_)) if self.older => Ok(()), // the HERO9 has no such command
            r => r,
        }
    }
    pub async fn shutter(&self, on: bool) -> Result<()> {
        self.act(if on { "/gopro/camera/shutter/start" } else { "/gopro/camera/shutter/stop" }, &[]).await
    }
    pub async fn highlight(&self) -> Result<()> { self.act("/gopro/media/hilight/moment", &[]).await }
    pub async fn load_preset(&self, id: i64) -> Result<()> { self.act("/gopro/camera/presets/load", &[("id", id.to_string())]).await }
    pub async fn preview_start(&self, port: u16) -> Result<()> { self.act("/gopro/camera/stream/start", &[("port", port.to_string())]).await }
    pub async fn preview_stop(&self) -> Result<()> { self.act("/gopro/camera/stream/stop", &[]).await }

    /// Starts the webcam picture. USB control must be off. `res` is 7 (720p) or 12 (1080p).
    pub async fn webcam_start(&self, res: i64, lens: i64, port: u16) -> Result<()> {
        let mut q = vec![("res", res.to_string()), ("fov", lens.to_string())];
        if !self.older { q.extend([("port", port.to_string()), ("protocol", "TS".into())]); }
        let r = self.get("/gopro/webcam/start", &q).await?;
        let code = r.status();
        // Refusals can arrive with an error number, whatever the HTTP status.
        let error = serde_json::from_str::<WebcamReply>(&r.text().await?).unwrap_or_default().error;
        if error != 0 { Err(CameraError::Webcam(error)) } else if code.is_success() { Ok(()) } else { Err(CameraError::Http(code.as_u16())) }
    }
    /// Stops the webcam and leaves webcam mode, so the camera can record again.
    pub async fn webcam_exit(&self) -> Result<()> {
        self.act("/gopro/webcam/stop", &[]).await?;
        self.act("/gopro/webcam/exit", &[]).await
    }
    pub async fn webcam_stop(&self) -> Result<()> { self.act("/gopro/webcam/stop", &[]).await }
    pub async fn webcam_running(&self) -> Result<bool> {
        Ok(matches!(self.json::<WebcamReply>("/gopro/webcam/status").await?.status, 2 | 3))
    }

    pub async fn set(&self, setting: i64, option: i64) -> Result<()> {
        let r = self.get("/gopro/camera/setting", &[("setting", setting.to_string()), ("option", option.to_string())]).await?;
        match r.status().as_u16() {
            200..=299 => Ok(()),
            403 => {
                let e: Rejection = serde_json::from_str(&r.text().await?).map_err(|e| CameraError::BadReply(e.to_string()))?;
                Err(CameraError::Rejected { code: e.error, options: if e.available_options.is_empty() { e.supported_options } else { e.available_options } })
            }
            c => Err(CameraError::Http(c)),
        }
    }

    /// Every option the camera knows for a setting. Changes nothing.
    /// Empty when the setting does not apply in the current mode.
    pub async fn all_options(&self, setting: i64) -> Result<Vec<Choice>> {
        match self.set(setting, NO_SUCH_OPTION).await {
            Err(CameraError::Rejected { code: 3 | 4, options }) => Ok(options),
            Err(CameraError::Rejected { .. }) | Err(CameraError::Http(_)) => Ok(vec![]),
            Ok(()) => Err(CameraError::BadReply(format!("setting {setting} accepted an option that does not exist"))),
            Err(e) => Err(e),
        }
    }

    /// The options allowed with the current video settings, or None if that cannot be learned.
    /// Works by asking for an option that is never allowed in the current combination.
    pub async fn allowed_options(&self, setting: i64, now: &State) -> Result<Option<Vec<i64>>> {
        let Some(blocked) = never_allowed(setting, now) else { return Ok(None) };
        match self.set(setting, blocked).await {
            Err(CameraError::Rejected { code: 3, options }) => Ok(Some(options.iter().map(|o| o.id).collect())),
            Ok(()) => {
                // The guess was wrong and the camera switched, so put the old value back.
                if let Some(old) = now.setting(setting) {
                    self.wait_ready(Duration::from_secs(5)).await?;
                    self.set(setting, old).await?;
                }
                Ok(None)
            }
            Err(CameraError::Rejected { .. } | CameraError::Http(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Waits until the camera is neither busy nor recording.
    pub async fn wait_ready(&self, limit: Duration) -> Result<State> {
        self.wait_for(limit, |s| !s.busy() && !s.recording()).await
    }
    pub async fn wait_for(&self, limit: Duration, ok: impl Fn(&State) -> bool) -> Result<State> {
        let end = tokio::time::Instant::now() + limit;
        loop {
            let s = self.state().await?;
            if ok(&s) {
                return Ok(s);
            }
            if tokio::time::Instant::now() > end {
                return Err(CameraError::Timeout);
            }
            tokio::time::sleep(Duration::from_millis(500)).await; // the camera's stated minimum poll period
        }
    }

    /// Opens a file on the camera for reading, starting at byte `from`.
    pub async fn open(&self, file: &FileRef, from: u64) -> Result<reqwest::Response> {
        if !file.is_safe() {
            return Err(CameraError::Forbidden(file.name.clone()));
        }
        let mut q = self.http.get(format!("{}{DOWNLOADS}{}/{}", self.base, file.dir, file.name));
        if from > 0 {
            q = q.header("Range", format!("bytes={from}-"));
        }
        let r = q.send().await?;
        if r.status().is_success() { Ok(r) } else { Err(CameraError::Http(r.status().as_u16())) }
    }
}

fn never_allowed(setting: i64, now: &State) -> Option<i64> {
    match setting {
        id::FPS => Some(if now.setting(id::ANTI_FLICKER) == Some(3) { 0 } else { 13 }), // 240 at 50 Hz, 200 at 60 Hz
        // A size from another shape. Older cameras have no shapes, so there every guess could be a real change.
        id::RESOLUTION => now.setting(id::ASPECT).map(|a| if a == 1 { 107 } else { 9 }),
        id::LENS if now.setting(id::MAX_LENS) == Some(0) => Some(7), // needs the Max Lens Mod
        _ => None,
    }
}

/// The camera's address, given one of this computer's addresses (172.2X.1YZ.*).
pub fn camera_for(local: Ipv4Addr) -> Option<String> {
    let [a, b, c, _] = local.octets();
    (a == 172 && (20..=29).contains(&b) && (100..=199).contains(&c)).then(|| format!("http://{a}.{b}.{c}.51:8080"))
}

/// Finds a camera connected by USB.
pub async fn discover() -> Option<(Client, Info)> {
    let found = if_addrs::get_if_addrs().ok()?;
    for i in found {
        let std::net::IpAddr::V4(ip) = i.ip() else { continue };
        let Some(base) = camera_for(ip) else { continue };
        let client = Client::new(&base);
        if let Ok(info) = client.info().await {
            return Some((client, info));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_commands_are_not_allowed() {
        for p in ALLOWED {
            let l = p.to_lowercase();
            for bad in ["update", "delete", "cohn", "format"] {
                assert!(!l.contains(bad), "{p} must not be allowed");
            }
            assert!(!l.split('/').any(|part| ["ota", "reset", "sleep", "storage"].contains(&part)), "{p} must not be allowed");
        }
    }
    #[tokio::test]
    async fn firmware_and_delete_calls_are_blocked_before_sending() {
        let c = Client::new("http://127.0.0.1:9");
        for p in ["/gp/gpSoftUpdate", "/gp/gpUpdate", "/gp/gpControl/command/storage/delete/all", "/gopro/media/delete/file"] {
            assert_eq!(c.act(p, &[]).await, Err(CameraError::Forbidden(p.into())));
        }
    }
    #[test]
    fn finds_camera_address_from_local_address() {
        assert_eq!(camera_for(Ipv4Addr::new(172, 27, 189, 55)).unwrap(), "http://172.27.189.51:8080");
        for ip in [[192, 168, 1, 5], [172, 17, 0, 1], [172, 30, 120, 1], [172, 25, 80, 1]] {
            assert_eq!(camera_for(ip.into()), None);
        }
    }
}
