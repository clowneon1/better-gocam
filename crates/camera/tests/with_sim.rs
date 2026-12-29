use camera::*;
use sim::Sim;
use std::time::Duration;
const SEC: Duration = Duration::from_secs(3);

async fn pair() -> (Sim, Client) { let s = Sim::start().await; let c = Client::new(&s.url()); (s, c) }

#[tokio::test]
async fn reads_camera_details() {
    let (_s, c) = pair().await;
    assert_eq!(c.info().await.unwrap().model_name, "HERO12 Black");
    assert_eq!(c.presets().await.unwrap().len(), 13);
    assert_eq!(c.last_captured().await.unwrap().file, "GX011983.MP4");
}
#[tokio::test]
async fn changes_a_setting() {
    let (s, c) = pair().await;
    c.set(id::RESOLUTION, 100).await.unwrap();
    assert_eq!(c.wait_ready(SEC).await.unwrap().setting(id::RESOLUTION), Some(100));
    assert_eq!(s.with(|x| x.setting(2)), 100);
}
#[tokio::test]
async fn rejected_setting_says_what_is_allowed() {
    let (_s, c) = pair().await;
    c.set(id::RESOLUTION, 100).await.unwrap();
    let e = c.set(id::FPS, 0).await.unwrap_err();
    assert!(e.to_string().contains("It allows: ") && e.to_string().contains("50") && e.to_string().contains("24"), "{e}");
}
#[tokio::test]
async fn learns_options_without_changing_anything() {
    let (s, c) = pair().await;
    let before = s.with(|x| x.state.clone());
    let now = c.state().await.unwrap();
    assert!(c.all_options(id::LENS).await.unwrap().iter().any(|o| o.id == 9 && o.name == "HyperView"));
    assert_eq!(c.allowed_options(id::RESOLUTION, &now).await.unwrap().unwrap().len(), 4);
    assert!(!c.allowed_options(id::LENS, &now).await.unwrap().unwrap().contains(&7));
    assert_eq!(c.allowed_options(135, &now).await.unwrap(), None);
    assert!(c.all_options(9999).await.unwrap().is_empty());
    assert_eq!(s.with(|x| x.state.clone()), before);
}
#[tokio::test]
async fn puts_the_old_value_back_if_a_probe_is_accepted() {
    let (s, c) = pair().await;
    let mut wrong = c.state().await.unwrap();
    wrong.settings.insert("108".into(), 3.into()); // out of date: the camera is really 16:9
    s.with(|x| x.state["settings"]["2"] = 1.into());
    wrong.settings.insert("2".into(), 1.into());
    assert_eq!(c.allowed_options(id::RESOLUTION, &wrong).await.unwrap(), None);
    assert_eq!(s.with(|x| x.setting(2)), 1);
}
#[tokio::test]
async fn runs_the_webcam() {
    let (s, c) = pair().await;
    c.webcam_start(12, 4, 18999).await.unwrap();
    assert!(c.webcam_running().await.unwrap());
    assert_eq!(s.with(|x| x.webcam), Some((12, 4)));
    c.webcam_exit().await.unwrap();
    assert!(!c.webcam_running().await.unwrap());
}
#[tokio::test]
async fn webcam_refusals_carry_the_camera_error() {
    let (_s, c) = pair().await;
    assert_eq!(c.webcam_start(1, 4, 18999).await.unwrap_err(), CameraError::Webcam(6), "4K");
    c.usb_control(true).await.unwrap();
    assert_eq!(c.webcam_start(12, 4, 18999).await.unwrap_err(), CameraError::Webcam(7));
}
#[tokio::test]
async fn unplugged_camera_is_reported() {
    let (s, c) = pair().await;
    s.with(|x| x.faults.offline = true);
    assert!(c.state().await.is_err());
    assert_eq!(Client::new("http://127.0.0.1:1").state().await.unwrap_err(), CameraError::Offline);
}
#[tokio::test]
async fn waiting_gives_up() {
    let (_s, c) = pair().await;
    assert_eq!(c.wait_for(Duration::from_millis(100), |_| false).await.unwrap_err(), CameraError::Timeout);
}
#[tokio::test]
async fn sets_the_clock() {
    let (_s, c) = pair().await;
    let t = Clock { date: "2026_12_29".into(), time: "14_05_09".into(), tzone: 330, dst: 0 };
    c.set_clock(&t).await.unwrap();
    assert_eq!(c.clock().await.unwrap(), t);
}
#[tokio::test]
async fn refuses_unsafe_file_names() {
    let (_s, c) = pair().await;
    assert!(matches!(c.open(&FileRef::new("100GOPRO", "../../etc"), 0).await, Err(CameraError::Forbidden(_))));
}
