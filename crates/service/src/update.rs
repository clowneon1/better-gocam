//! Updates, the same way agentpaw does it: asks GitHub for the newest release, and installs it only when the
//! user says so. The installer must match the size and SHA-256 that GitHub lists for it.
use crate::{Config, Engine};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, net::SocketAddr, path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "https://github.com/clowneon1/better-gocam";
const MAX_ANSWER: u64 = 1024 * 1024;
const MAX_INSTALLER: u64 = 200 * 1024 * 1024;
/// GitHub is asked at most this often, however often the window opens.
const REST: Duration = Duration::from_secs(3600);

type Res<T> = Result<T, String>;
/// Reads an address, up to this many bytes. Tests pass their own.
type Fetch<'a> = &'a dyn Fn(&str, u64) -> Res<Vec<u8>>;

/// Where updates come from.
#[derive(Clone, Debug)]
pub struct Updates { latest: String, releases: String, real: bool }
impl Updates {
    pub fn github() -> Self { Self { latest: "https://api.github.com/repos/clowneon1/better-gocam/releases/latest".into(), releases: format!("{REPO}/releases"), real: true } }
    /// For tests: a local server. Everything runs as usual, but the installer is never started.
    pub fn test(base: &str) -> Self { Self { latest: format!("{base}/latest"), releases: base.into(), real: false } }
}

/// What the About page shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version: String,
    /// It is newer than this app.
    pub newer: bool,
    /// The release's page.
    pub notes: String,
    /// The start of that page's text, in Markdown.
    pub body: String,
    /// The installer's size. None if this copy cannot update itself.
    pub bytes: Option<u64>,
}
#[derive(Debug)]
struct Installer { url: String, bytes: u64, sha256: String }
struct Release { version: String, body: String, installer: Option<Installer> }

/// "1.2.3" as numbers.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten()).collect();
    parts?.try_into().ok()
}
fn file_name(version: &str) -> String { format!("better-gocam_{version}_x64-setup.exe") }

fn parse(text: &[u8], releases: &str) -> Res<Release> {
    let broken = || "GitHub's answer about the newest version could not be read. Try again later.".to_string();
    let v: Value = serde_json::from_slice(text).map_err(|_| broken())?;
    let version = v["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or_else(broken)?;
    numbers(version).ok_or_else(broken)?;
    // Only the file this repository's release build makes, from that release.
    let name = file_name(version);
    let url = format!("{releases}/download/v{version}/{name}");
    let installer = v["assets"].as_array().and_then(|all| all.iter().find(|a| a["name"] == name.as_str())).and_then(|a| {
        let bytes = a["size"].as_u64().filter(|b| (1..=MAX_INSTALLER).contains(b))?;
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
        (a["browser_download_url"] == url.as_str()).then_some(Installer { url, bytes, sha256 })
    });
    Ok(Release { version: version.into(), body: v["body"].as_str().unwrap_or_default().chars().take(4000).collect(), installer })
}
fn newer(r: &Release, mine: &str) -> bool { numbers(&r.version) > numbers(mine) }

fn check(from: &Updates, mine: &str, installed: bool, fetch: Fetch) -> Res<Update> {
    let r = parse(&fetch(&from.latest, MAX_ANSWER)?, &from.releases)?;
    Ok(Update { newer: newer(&r, mine), notes: format!("{}/tag/v{}", from.releases, r.version), body: r.body, bytes: r.installer.filter(|_| installed).map(|i| i.bytes), version: r.version })
}

/// Saves the newest release's installer in `folder` and checks it. Asks GitHub again, so the window cannot choose what gets installed.
/// The file stays open: until it is dropped, Windows lets nobody change what was checked.
fn download(from: &Updates, mine: &str, folder: &Path, fetch: Fetch) -> Res<(PathBuf, File)> {
    let r = parse(&fetch(&from.latest, MAX_ANSWER)?, &from.releases)?;
    if !newer(&r, mine) { return Err("You already have the newest version.".into()); }
    let i = r.installer.ok_or("This release has no installer to download. See its page.")?;
    let wrong = || "The download does not match what GitHub lists, so it was not installed. Try again.".to_string();
    let matches = |b: &[u8]| b.len() as u64 == i.bytes && Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>() == i.sha256;
    let bytes = fetch(&i.url, i.bytes)?;
    if !matches(&bytes) { return Err(wrong()); }
    let failed = |e: std::io::Error| format!("The update could not be saved: {e}");
    std::fs::create_dir_all(folder).map_err(failed)?;
    let path = folder.join(file_name(&r.version));
    std::fs::write(&path, &bytes).map_err(failed)?;
    let mut open = File::options();
    open.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 1); // others may only read
    let (mut file, mut saved) = (open.open(&path).map_err(failed)?, vec![]);
    file.read_to_end(&mut saved).map_err(failed)?;
    if matches(&saved) { Ok((path, file)) } else { Err(wrong()) }
}

/// Whether the installer put this copy here: its uninstaller is beside it.
fn installed() -> bool { std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").exists()) }

/// Starts the installer, which shows a progress bar and opens the app again. Waits until the user has answered Windows' question.
#[cfg(windows)]
fn run(installer: &Path) -> Res<()> {
    use windows::{core::{w, HSTRING, PCWSTR}, Win32::{Foundation::ERROR_CANCELLED, UI::{Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW}, WindowsAndMessaging::SW_SHOWNORMAL}}};
    let file = HSTRING::from(installer.as_os_str());
    let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, lpVerb: w!("runas"), lpFile: PCWSTR(file.as_ptr()), lpParameters: w!("/P /R /UPDATE"), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    unsafe { ShellExecuteExW(&mut i) }.map_err(|e| if e.code() == ERROR_CANCELLED.to_hresult() { "Windows did not get your permission, so nothing was changed.".into() } else { format!("The update could not be started: {e}") })
}
#[cfg(not(windows))]
fn run(_: &Path) -> Res<()> { Err("This copy cannot update itself. Get the new version from the release page.".into()) }

/// Looks up a host as usual, but puts the address that answers first at the front. GitHub has several, they are tried one by one,
/// and one that a network cannot reach costs seconds every time.
#[derive(Debug, Default)]
struct QuickestFirst(ureq::unversioned::resolver::DefaultResolver);
impl ureq::unversioned::resolver::Resolver for QuickestFirst {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: ureq::unversioned::transport::NextTimeout) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut found = self.0.resolve(uri, config, timeout)?;
        if let Some(best) = quickest(&found) { found[..=best].rotate_right(1); }
        Ok(found)
    }
}
fn quickest(all: &[SocketAddr]) -> Option<usize> {
    let (tell, answers) = std::sync::mpsc::channel();
    for (i, a) in all.iter().copied().enumerate() {
        let tell = tell.clone();
        std::thread::spawn(move || if std::net::TcpStream::connect_timeout(&a, Duration::from_secs(5)).is_ok() { let _ = tell.send(i); });
    }
    drop(tell); // so the wait ends when every address has failed
    answers.recv().ok()
}

/// Reads an address and tells how much of `limit` is here, 0 to 100. Sends nothing but the app's name.
fn get(url: &str, limit: u64, https_only: bool, tell: &dyn Fn(u8)) -> Res<Vec<u8>> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let config = ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .https_only(https_only).max_redirects(3).user_agent("better-gocam")
        .timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(30))).timeout_global(Some(Duration::from_secs(600)))
        .build();
    let agent = ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::default(), QuickestFirst::default());
    let mut r = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => "No version has been published yet.".to_string(),
        ureq::Error::StatusCode(c) => format!("GitHub answered with an error ({c}). Try again later."),
        _ => "GitHub could not be reached. Check your internet connection.".into(),
    })?;
    let (mut body, mut bytes, mut chunk, mut told) = (r.body_mut().with_config().limit(limit).reader(), vec![], [0; 16 * 1024], None);
    loop {
        let percent = (bytes.len() as u64 * 100 / limit.max(1)).min(100) as u8;
        if told != Some(percent) { told = Some(percent); tell(percent); }
        match body.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err("The download stopped. Try again.".into()),
        }
    }
}

/// The pages the About page links to. The window cannot open any other address.
pub(crate) fn page(name: &str, update: Option<&Update>) -> Option<String> {
    match name {
        "website" => Some("https://clowneon1.github.io/better-gocam/".into()),
        "source" => Some(REPO.into()),
        "problem" => Some(format!("{REPO}/issues")),
        "licence" => Some(format!("{REPO}/blob/main/LICENSE")),
        "release" => update.map(|u| u.notes.clone()),
        _ => None,
    }
}

impl Config { fn can_update(&self) -> bool { self.updates.as_ref().is_some_and(|u| !u.real || installed()) } }
impl Engine {
    /// Asks for the newest version, unless that was done a short while ago.
    pub async fn check_update(self: &Arc<Self>) {
        let Some(from) = self.config.updates.clone() else { return };
        let mut asked = self.asked.lock().await;
        if asked.is_some_and(|t: Instant| t.elapsed() < REST) || self.snapshot().updating.is_some() { return; }
        self.edit(|s| s.update_error = None);
        let can = self.config.can_update();
        let r = tokio::task::spawn_blocking(move || check(&from, VERSION, can, &|u, n| get(u, n, from.real, &|_| ()))).await.unwrap_or_else(|e| Err(e.to_string()));
        if r.is_ok() { *asked = Some(Instant::now()); }
        self.edit(|s| match r { Ok(u) => s.update = Some(u), Err(e) => s.update_error = Some(e) });
    }
    /// Downloads the newest version and starts its installer. The desktop app then closes, and the installer opens the new one.
    pub async fn install_update(self: &Arc<Self>) -> Res<()> {
        let from = self.config.updates.clone().filter(|_| self.config.can_update()).ok_or("This copy cannot update itself. Get the new version from the release page.")?;
        let s = self.snapshot();
        if s.recording { return Err("Stop recording first.".into()); }
        if s.copy.is_some_and(|c| !c.done && c.error.is_none()) { return Err("Wait until your files are copied.".into()); }
        let mut busy = true;
        self.edit(|s| if s.updating.is_none() { busy = false; s.updating = Some(0); s.update_error = None; });
        if busy { return Ok(()); }
        let e = self.clone();
        let r = tokio::task::spawn_blocking(move || {
            let folder = std::env::temp_dir().join(if from.real { "better-gocam-update".into() } else { format!("better-gocam-update-test-{}", std::process::id()) });
            // The release's description comes first. Only the installer counts as progress.
            let (path, held) = download(&from, VERSION, &folder, &|u, n| get(u, n, from.real, &|p| if u != from.latest { e.edit(|s| s.updating = Some(p)) }))?;
            if from.real { run(&path)?; } else { drop(held); let _ = std::fs::remove_dir_all(&folder); }
            Ok(())
        }).await.unwrap_or_else(|e| Err(e.to_string()));
        self.edit(|s| match &r { Ok(()) => s.installing = true, Err(e) => { s.updating = None; s.update_error = Some(e.clone()); } });
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const SETUP: &[u8] = b"an installer";

    fn release(version: &str) -> Value {
        let hash: String = Sha256::digest(SETUP).iter().map(|b| format!("{b:02x}")).collect();
        let name = file_name(version);
        json!({ "tag_name": format!("v{version}"), "body": "- **Quicker.**", "assets": [{ "name": name, "size": SETUP.len(), "digest": format!("sha256:{hash}"), "browser_download_url": format!("{REPO}/releases/download/v{version}/{name}") }] })
    }
    fn serve(release: Value, setup: &'static [u8]) -> impl Fn(&str, u64) -> Res<Vec<u8>> {
        move |url, _| Ok(if url == Updates::github().latest { release.to_string().into_bytes() } else { setup.to_vec() })
    }
    fn ask(r: Value, mine: &str, installed: bool) -> Res<Update> { check(&Updates::github(), mine, installed, &serve(r, SETUP)) }

    #[test]
    fn only_a_higher_version_is_newer() {
        let newer = |latest: &str, mine: &str| ask(release(latest), mine, true).unwrap().newer;
        assert!(newer("1.1.2", "1.1.1"));
        assert!(newer("1.10.0", "1.9.9"), "numbers, not letters");
        assert!(!newer("1.1.1", "1.1.1"));
        assert!(!newer("1.1.0", "1.1.1"));
        assert!(numbers(VERSION).is_some(), "this app's own version can be compared");
    }
    #[test]
    fn the_answer_has_the_size_and_the_release_page() {
        let u = ask(release("1.2.0"), "1.0.0", true).unwrap();
        assert_eq!((u.version.as_str(), u.bytes, u.body.as_str()), ("1.2.0", Some(SETUP.len() as u64), "- **Quicker.**"));
        assert_eq!(u.notes, "https://github.com/clowneon1/better-gocam/releases/tag/v1.2.0");
        assert_eq!(ask(release("1.2.0"), "1.0.0", false).unwrap().bytes, None, "a copy that was not installed is told, but cannot update itself");
    }
    #[test]
    fn strange_answers_are_refused() {
        for t in [json!({}), json!({ "tag_name": "v1.2" }), json!({ "tag_name": "v1.2.3/../x" }), json!({ "tag_name": "v1.+2.3" })] { assert!(ask(t.clone(), "1.0.0", true).is_err(), "{t}"); }
        for (field, value) in [("browser_download_url", json!("https://example.com/better-gocam_1.2.0_x64-setup.exe")), ("digest", Value::Null), ("size", json!(MAX_INSTALLER + 1)), ("name", json!("other.exe"))] {
            let mut bad = release("1.2.0");
            bad["assets"][0][field] = value;
            assert_eq!(ask(bad, "1.0.0", true).unwrap().bytes, None, "{field}");
        }
    }
    #[test]
    fn only_a_matching_and_newer_installer_is_saved_and_nobody_can_swap_it() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, from) = (dir.path().join("new"), Updates::github());
        assert!(download(&from, "1.2.0", &folder, &serve(release("1.2.0"), SETUP)).unwrap_err().contains("already"));
        assert!(download(&from, "1.0.0", &folder, &serve(release("1.2.0"), b"an evil file")).unwrap_err().contains("does not match"));
        assert!(!folder.exists(), "nothing was saved");
        let (path, held) = download(&from, "1.0.0", &folder, &serve(release("1.2.0"), SETUP)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), SETUP);
        if cfg!(windows) { assert!(std::fs::write(&path, b"an evil file").is_err() && std::fs::remove_file(&path).is_err()); }
        drop(held);
    }
    #[test]
    fn only_our_own_pages_open() {
        for p in ["website", "source", "problem", "licence"] { assert!(page(p, None).unwrap().starts_with("https://"), "{p}"); }
        assert_eq!(page("release", None), None);
        assert_eq!(page("https://example.com", None), None);
        assert_eq!(page("release", Some(&ask(release("1.2.0"), "1.0.0", true).unwrap())).unwrap(), format!("{REPO}/releases/tag/v1.2.0"));
    }
    #[test]
    #[ignore = "needs the internet: cargo test -p service --lib -- --ignored"]
    fn github_answers_and_its_installer_downloads() {
        let (from, dir) = (Updates::github(), tempfile::tempdir().unwrap());
        match download(&from, "0.0.0", dir.path(), &|u, n| get(u, n, true, &|_| ())) {
            Ok((path, _held)) => assert!(std::fs::metadata(path).unwrap().len() > 1_000_000),
            Err(e) => assert_eq!(e, "No version has been published yet."),
        }
        assert!(get("http://github.com", 1000, true, &|_| ()).is_err(), "never without encryption");
    }
    #[test]
    fn the_address_that_answers_first_is_used() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let shut = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); l.local_addr().unwrap() };
        assert_eq!(quickest(&[shut, l.local_addr().unwrap()]), Some(1));
        assert_eq!(quickest(&[shut]), None);
    }
}
