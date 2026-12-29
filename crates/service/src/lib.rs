//! The app itself, without a window: keeps the camera connected, runs Studio actions,
//! copies files, and serves the interface to this computer only.

mod copy;
mod dot;
mod engine;
mod mp4;
#[cfg(windows)]
mod output;
mod preview;
mod saver;
mod store;
mod ts;
mod update;
mod web;
pub use dot::red_dot;
pub use look::{Look, View, FILTERS};
pub use engine::{Config, Copy, Engine, Mode, Output, Snapshot, Webcam};
pub use ts::{Demux, Frame};
pub use update::{Update, Updates};

use std::{net::SocketAddr, sync::Arc};

/// Where the installed app keeps its settings and the filters the user added.
pub fn data_dir() -> Option<std::path::PathBuf> { dirs::config_dir().map(|d| d.join("Better GoCam")) }

/// Takes the camera for other apps out of Windows. The uninstaller asks for this.
pub fn remove_camera() -> Result<(), String> {
    #[cfg(windows)]
    if vcam::installed() { return vcam::remove(); }
    Ok(())
}

pub struct Running { pub addr: SocketAddr, pub token: String, pub engine: Arc<Engine> }
impl Running {
    /// The token sits after '#', so browsers never send it in a request line.
    pub fn url(&self) -> String { format!("http://{}/#{}", self.addr, self.token) }
}

/// Starts on `port` if it is free, otherwise on any port. The window remembers choices such as
/// the theme per address, so the desktop app asks for the same port every time.
pub async fn start_preferring(config: Config, port: u16) -> std::io::Result<Running> {
    match start(config.clone(), port).await { Err(_) => start(config, 0).await, ok => ok }
}

/// Starts the app service. Port 0 picks a free port.
pub async fn start(config: Config, port: u16) -> std::io::Result<Running> {
    let token: String = { use rand::Rng; rand::rng().sample_iter(rand::distr::Alphanumeric).take(32).map(char::from).collect() };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let addr = listener.local_addr()?;
    let engine = Engine::start(config);
    let app = web::router(engine.clone(), token.clone(), addr.port());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    Ok(Running { addr, token, engine })
}
