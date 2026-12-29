//! Checks on the real camera. Never part of the default run:
//!   cargo test -p camera --test real -- --ignored --test-threads=1
//! They restore what they change. `records_and_stops` leaves one short video on the card.
use camera::*;
use std::time::Duration;
const SEC: Duration = Duration::from_secs(10);

async fn connect() -> Client {
    let (c, info) = discover().await.expect("plug the camera in and turn it on");
    assert!(info.model_name.contains("HERO"));
    c.usb_control(true).await.unwrap();
    c.wait_ready(SEC).await.unwrap();
    c
}

#[tokio::test]
#[ignore = "needs the real camera"]
async fn changes_and_restores_resolution() {
    let c = connect().await;
    let before = c.state().await.unwrap();
    let old = before.setting(id::RESOLUTION).unwrap();
    let new = c.allowed_options(id::RESOLUTION, &before).await.unwrap().unwrap().into_iter().find(|o| *o != old).unwrap();
    c.set(id::RESOLUTION, new).await.unwrap();
    let changed = c.wait_ready(SEC).await.unwrap().setting(id::RESOLUTION);
    c.set(id::RESOLUTION, old).await.unwrap();
    let after = c.wait_ready(SEC).await.unwrap();
    assert_eq!(changed, Some(new));
    assert_eq!(after.settings, before.settings, "every setting is as it was");
}

#[tokio::test]
#[ignore = "needs the real camera"]
async fn records_and_stops() {
    let c = connect().await;
    let before = c.last_captured().await.unwrap();
    c.shutter(true).await.expect("the camera starts recording");
    let started = c.wait_for(SEC, State::recording).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    c.shutter(false).await.unwrap();
    started.unwrap();
    c.wait_ready(SEC).await.unwrap();
    assert_ne!(c.last_captured().await.unwrap().file, before.file);
}
