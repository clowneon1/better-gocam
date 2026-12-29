#[tokio::main]
async fn main() {
    let port = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8080);
    let sim = sim::Sim::on(port).await;
    println!("Simulated HERO12 Black at {}", sim.url());
    let _ = tokio::signal::ctrl_c().await;
}
