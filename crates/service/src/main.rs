//! Runs the app in a browser, for development and interface tests.
//! service [--record] [--port N] [--camera http://127.0.0.1:8080] [--save DIR] [--output NAME] [--data DIR] [--updates http://127.0.0.1:9000]
#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let mut c = service::Config::default();
    c.camera = arg("--camera");
    if args.iter().any(|a| a == "--record") { c.mode = service::Mode::Record; }
    if let Some(n) = arg("--output") { c.output = service::Output::Share(n); }
    if let Some(d) = arg("--save") { c.save_dir = d.into(); }
    c.updates = arg("--updates").map(|u| service::Updates::test(&u)); // a test server, never GitHub
    c.data_dir = arg("--data").map(Into::into);
    if let Some(p) = arg("--preview-port").and_then(|p| p.parse().ok()) { c.preview_port = p; }
    let r = service::start(c, arg("--port").and_then(|p| p.parse().ok()).unwrap_or(0)).await.expect("start");
    println!("{}", r.url());
    let _ = tokio::signal::ctrl_c().await;
    r.engine.shutdown().await;
}
