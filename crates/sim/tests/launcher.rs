//! Some installs of FFmpeg are only a small launcher that starts the real program (Chocolatey on Windows, for example).
//! Ending the launcher does not end the real one, but an unplugged camera must still stop sending.
use sim::Sim;
use std::time::Duration;

/// How many packets arrive within a second.
async fn packets(s: &tokio::net::UdpSocket) -> usize {
    let (mut b, mut n, end) = ([0; 2048], 0, tokio::time::Instant::now() + Duration::from_secs(1));
    while tokio::time::timeout_at(end, s.recv(&mut b)).await.is_ok() { n += 1; }
    n
}
#[tokio::test]
async fn unplugging_ends_the_picture_when_ffmpeg_is_a_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(if cfg!(windows) { "launcher.cmd" } else { "launcher.sh" });
    std::fs::write(&f, if cfg!(windows) { "@ffmpeg %*\r\n" } else { "#!/bin/sh\nffmpeg \"$@\"\n" }).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&f, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    std::env::set_var("FFMPEG", &f); // the only test in this program, so nothing else reads it
    let (sim, s) = (Sim::start().await, tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let r = reqwest::get(format!("{}/gopro/webcam/start?res=12&fov=4&port={}", sim.url(), s.local_addr().unwrap().port())).await.unwrap();
    assert!(r.status().is_success());
    let mut before = 0;
    for _ in 0..30 { before = packets(&s).await; if before > 5 { break; } }
    assert!(before > 5, "the picture runs");
    sim.with(|c| c.unplug());
    packets(&s).await; // what was already on its way
    assert_eq!(packets(&s).await, 0, "nothing comes from an unplugged camera");
}
