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
async fn runs_the_webcam_and_restores_its_lens() {
    let c = connect().await;
    let before = c.state().await.unwrap();
    let old = before.setting(id::WEBCAM_LENS).unwrap();
    c.usb_control(false).await.unwrap();
    for lens in [0, 2, 3, 4, old] {
        c.webcam_start(12, lens, 8554).await.unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(c.webcam_running().await.unwrap(), "lens {lens}");
        assert!(c.state().await.is_ok(), "status can be read while the webcam runs");
        c.webcam_stop().await.unwrap();
    }
    c.webcam_exit().await.unwrap();
    // For half a second after webcam mode the camera reports Hypersmooth as off.
    let mut after = c.wait_ready(SEC).await.unwrap();
    for _ in 0..10 { if after.settings == before.settings { break; } tokio::time::sleep(Duration::from_millis(500)).await; after = c.state().await.unwrap(); }
    assert_eq!(after.settings, before.settings);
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
