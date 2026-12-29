use crate::Engine;
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Query, Request, State},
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
        .route("/setting", post(setting))
        .route("/preset", post(|State(e): E, Json(b): Json<Id>| async move { done(e.load_preset(b.id).await) }))
        .route("/record", post(|State(e): E| async move { done(e.record().await) }))
        .route("/stop", post(|State(e): E| async move { done(e.stop().await) }))
        .route("/highlight", post(|State(e): E| async move { done(e.highlight().await) }))
        .route("/clock", post(|State(e): E| async move { done(e.fix_clock().await) }))
        .route("/auto-copy", post(|State(e): E, Json(b): Json<On>| async move { e.set_auto_copy(b.on); done(Ok(())) }))
        .route("/copy/dismiss", post(|State(e): E| async move { e.dismiss_copy(); done(Ok(())) }))
        .route("/copy/retry", post(|State(e): E| async move { tokio::spawn(async move { e.copy_last().await }); done(Ok(())) }))
        .route("/folder", post(|State(e): E| async move { done(open_folder(&e.config.save_dir)) }))
        .layer(axum::middleware::from_fn_with_state(lock.clone(), need_token))
        .with_state(engine);
    Router::new().nest("/api", api).fallback(files).layer(axum::middleware::from_fn_with_state(lock, local_only))
}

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

/// Sends the newest picture. A slow window skips pictures instead of falling behind.
async fn preview(e: Arc<Engine>, mut ws: WebSocket) {
    let mut rx = e.frames.subscribe();
    rx.mark_changed();
    while rx.changed().await.is_ok() {
        let f = rx.borrow_and_update().clone();
        if let Some(f) = f { if ws.send(Message::Binary(f)).await.is_err() { return; } }
    }
}

fn open_folder(p: &std::path::Path) -> Result<(), String> {
    let app = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::fs::create_dir_all(p).and_then(|_| std::process::Command::new(app).arg(p).spawn()).map(drop).map_err(|e| format!("Could not open the folder: {e}"))
}

async fn files(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') { "" => "index.html", p => p };
    let Some(f) = Ui::get(path) else { return StatusCode::NOT_FOUND.into_response() };
    let kind = match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8", "js" => "text/javascript", "css" => "text/css", "woff2" => "font/woff2", "svg" => "image/svg+xml", _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, kind), (header::CONTENT_SECURITY_POLICY, "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; connect-src 'self' ws://127.0.0.1:*")], f.data).into_response()
}
