use crate::Engine;
use axum::{
    extract::{DefaultBodyLimit, ws::{Message, WebSocket, WebSocketUpgrade}, Query, Request, State},
    http::{header, StatusCode, Uri},
    middleware::Next,
    response::{sse::{Event, KeepAlive, Sse}, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use std::{convert::Infallible, sync::Arc, time::Duration};

#[derive(rust_embed::RustEmbed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
struct Ui;

type E = State<Arc<Engine>>;
#[derive(Clone)]
struct Lock { token: String, port: u16 }

pub fn router(engine: Arc<Engine>, token: String, port: u16) -> Router {
    let lock = Lock { token, port };
    let api = Router::new()
        .route("/state", get(|State(e): E| async move { Json(e.snapshot()) }))
        .route("/events", get(events))
        .route("/preview", get(|State(e): E, ws: WebSocketUpgrade| async move { ws.on_upgrade(move |s| preview(e, s)) }))
        .route("/allowed", get(allowed))
        .route("/mode", post(|State(e): E, Json(b): Json<Tab>| async move { done(e.set_mode(b.mode).await) }))
        .route("/webcam", post(|State(e): E, Json(b): Json<Cam>| async move { done(e.set_webcam(b.lens, b.res, b.hz).await) }))
        .route("/look", get(|State(e): E| async move { table(e.grade().map(|g| g.table.half_floats())) }).post(set_look))
        .route("/view", post(|State(e): E, Json(v): Json<crate::View>| async move { Json(e.set_view(v)) }))
        .route("/freeze", post(|State(e): E, Json(b): Json<On>| async move { e.freeze(b.on); done(Ok(())) }))
        .route("/hotkeys", post(|State(e): E, Json(b): Json<On>| async move { e.set_hotkeys(b.on); done(Ok(())) }))
        .route("/autostart", post(|State(e): E, Json(b): Json<On>| async move { e.set_autostart(b.on); done(Ok(())) }))
        .route("/look/use", post(|State(e): E, Json(b): Json<Named>| async move { done(e.use_preset(&b.name).await) }))
        .route("/look/save", post(|State(e): E, Json(b): Json<Named>| async move { done(e.save_preset(&b.name)) }))
        .route("/look/delete", post(|State(e): E, Json(b): Json<Named>| async move { e.delete_preset(&b.name); done(Ok(())) }))
        .route("/look/try", post(try_look))
        .route("/look/filter", post(|State(e): E, Json(b): Json<Cube>| async move { done(e.add_filter(&b.name, &b.text)) }).layer(DefaultBodyLimit::max(80 << 20)))
        .route("/look/filter/delete", post(|State(e): E, Json(b): Json<Named>| async move { done(e.remove_filter(&b.name)) }))
        .route("/setting", post(setting))
        .route("/preset", post(|State(e): E, Json(b): Json<Id>| async move { done(e.load_preset(b.id).await) }))
        .route("/record", post(|State(e): E| async move { done(e.record().await) }))
        .route("/stop", post(|State(e): E| async move { done(e.stop().await) }))
        .route("/highlight", post(|State(e): E| async move { done(e.highlight().await) }))
        .route("/clock", post(|State(e): E| async move { done(e.fix_clock().await) }))
        .route("/auto-copy", post(|State(e): E, Json(b): Json<On>| async move { e.set_auto_copy(b.on); done(Ok(())) }))
        .route("/gpu", post(|State(e): E, Json(b): Json<On>| async move { e.set_gpu(b.on); done(Ok(())) }))
        .route("/copy/dismiss", post(|State(e): E| async move { e.dismiss_copy(); done(Ok(())) }))
        .route("/copy/retry", post(|State(e): E| async move { tokio::spawn(async move { e.copy_last().await }); done(Ok(())) }))
        .route("/update/check", post(|State(e): E| async move { e.check_update().await; done(Ok(())) }))
        .route("/update/install", post(|State(e): E| async move { done(e.install_update().await) }))
        .route("/open", post(|State(e): E, Json(b): Json<Named>| async move { done(crate::update::page(&b.name, e.snapshot().update.as_ref()).ok_or("There is no such page.".into()).and_then(|p| show(p.as_ref()))) }))
        .route("/folder", post(|State(e): E| async move { done(open_folder(&e.config.save_dir)) }))
        .layer(axum::middleware::from_fn_with_state(lock.clone(), need_token))
        .with_state(engine);
    Router::new().nest("/api", api).fallback(files).layer(axum::middleware::from_fn_with_state(lock, local_only))
}

#[derive(Deserialize)] struct Tab { mode: crate::Mode }
#[derive(Deserialize)] struct Cam { lens: Option<i64>, res: Option<i64>, hz: Option<i64> }
#[derive(Deserialize)] struct Cube { name: String, text: String }
#[derive(Deserialize)] struct Named { name: String }
#[derive(Deserialize)] struct Id { id: i64 }
#[derive(Deserialize)] struct On { on: bool }
#[derive(Deserialize)] struct Set { setting: i64, option: i64 }
#[derive(Deserialize)] struct Which { setting: i64 }

fn done(r: Result<(), String>) -> Response {
    match r { Ok(()) => Json(serde_json::json!({})).into_response(), Err(e) => fail(e) }
}
fn fail(e: String) -> Response { (StatusCode::CONFLICT, Json(serde_json::json!({ "error": e }))).into_response() }

/// Refuses other host names, so a web page cannot reach the app through a DNS trick.
async fn local_only(State(l): State<Lock>, r: Request, next: Next) -> Response {
    let host = r.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default();
    if host != format!("127.0.0.1:{}", l.port) { return StatusCode::FORBIDDEN.into_response(); }
    next.run(r).await
}
/// EventSource and WebSocket cannot send headers, so those two may pass the token in the address.
async fn need_token(State(l): State<Lock>, r: Request, next: Next) -> Response {
    let head = r.headers().get("x-token").and_then(|h| h.to_str().ok()) == Some(l.token.as_str());
    let query = r.method() == "GET" && r.uri().query().is_some_and(|q| q.split('&').any(|p| p.strip_prefix("token=") == Some(l.token.as_str())));
    if head || query { next.run(r).await } else { StatusCode::UNAUTHORIZED.into_response() }
}

/// A color table as the window's graphics code takes it. Nothing means: colors stay as they are.
fn table(t: Option<Vec<u8>>) -> Response {
    match t { Some(b) => ([(header::CONTENT_TYPE, "application/octet-stream")], b).into_response(), None => StatusCode::NO_CONTENT.into_response() }
}
async fn set_look(State(e): E, Json(l): Json<crate::Look>) -> Response {
    match e.set_look(l) { Ok(()) => table(e.grade().map(|g| g.table.half_floats())), Err(x) => fail(x) }
}
async fn try_look(State(e): E, Json(l): Json<crate::Look>) -> Response {
    match e.try_look(l) { Ok(t) => table(Some(t.half_floats())), Err(x) => fail(x) }
}
async fn setting(State(e): E, Json(b): Json<Set>) -> Response { done(e.set(b.setting, b.option).await) }
async fn allowed(State(e): E, Query(q): Query<Which>) -> Response {
    match e.allowed(q.setting).await { Ok(v) => Json(v).into_response(), Err(x) => fail(x) }
}

async fn events(State(e): E) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let mut rx = e.watch();
    rx.mark_changed();
    let s = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.changed().await.ok()?;
        let v = rx.borrow_and_update().clone();
        Some((Ok(Event::default().json_data(v).unwrap()), rx))
    });
    Sse::new(s).keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
}

/// Sends the compressed pictures: one byte that says if it is a key picture, the time, then the picture.
/// A window that falls behind continues at the next key picture.
async fn preview(e: Arc<Engine>, mut ws: WebSocket) {
    use tokio::sync::broadcast::error::RecvError;
    let (mut rx, mut fresh) = (e.frames.subscribe(), false);
    loop {
        // Notice a closed window at once, so the camera can stop sending.
        let f = tokio::select! {
            r = rx.recv() => match r { Ok(f) => f, Err(RecvError::Lagged(_)) => { fresh = false; continue } Err(RecvError::Closed) => return },
            m = ws.recv() => match m { Some(Ok(_)) => continue, _ => return },
        };
        fresh |= f.key;
        if !fresh { continue; }
        let mut b = Vec::with_capacity(9 + f.data.len());
        b.push(f.key as u8);
        b.extend((f.micros as f64).to_le_bytes());
        b.extend(&f.data);
        if ws.send(Message::Binary(b.into())).await.is_err() { return; }
    }
}

fn open_folder(p: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(p).map_err(|e| format!("Could not open the folder: {e}"))?;
    show(p.as_os_str())
}
/// Opens a folder, or a web page in the user's browser.
fn show(what: &std::ffi::OsStr) -> Result<(), String> {
    let app = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(app).arg(what).spawn().map(drop).map_err(|e| format!("Could not open it: {e}"))
}

async fn files(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') { "" => "index.html", p => p };
    let Some(f) = Ui::get(path) else { return StatusCode::NOT_FOUND.into_response() };
    let kind = match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8", "js" => "text/javascript", "css" => "text/css", "woff2" => "font/woff2", "svg" => "image/svg+xml", _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, kind), (header::CONTENT_SECURITY_POLICY, "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; connect-src 'self' ws://127.0.0.1:*")], f.data).into_response()
}
