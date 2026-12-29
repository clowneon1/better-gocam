//! Receives the live picture. It stays compressed here: whoever shows it decodes it, on the graphics card.

use crate::{ts::Demux, Engine, Mode};
use camera::Client;
use std::{net::IpAddr, path::PathBuf, sync::Arc, time::{Duration, Instant}};

/// How long the picture keeps running after the last viewer left.
const UNWATCHED: Duration = Duration::from_secs(2);

/// FFMPEG, then a copy beside the app, then the usual places.
pub fn ffmpeg() -> PathBuf {
    if let Ok(p) = std::env::var("FFMPEG") { return p.into(); }
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(name)));
    beside.into_iter().chain(["/opt/homebrew/bin/ffmpeg".into(), "/usr/local/bin/ffmpeg".into()]).find(|p| p.exists()).unwrap_or_else(|| name.into())
}

/// Keeps the live picture running while someone watches, and restarts it if the camera stops sending.
pub async fn run(e: Arc<Engine>, c: Client) {
    let mut wait = 1;
    loop {
        // Nobody is looking: let the camera and this computer rest.
        while !e.needs_video() { tokio::time::sleep(Duration::from_millis(200)).await; }
        let result = once(&e, &c).await;
        e.finish_local().await; // the stream ended, so save what there is
        let worked = matches!(result, Ok(true));
        e.edit(|s| { s.preview_live = false; s.video_error = result.err().map(|x| x.to_string()); });
        wait = if worked { 1 } else { (wait * 2).min(15) };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

async fn once(e: &Arc<Engine>, c: &Client) -> std::io::Result<bool> {
    let bad = std::io::Error::other::<String>;
    // Recording's preview takes any port on every model, only the webcam does not.
    let port = if c.older() && e.snapshot().mode != Mode::Record { camera::OLD_PORT } else { e.config.preview_port };
    let from: IpAddr = c.host().parse().map_err(|_| bad("address".into()))?;
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None)?;
    let _ = socket.set_recv_buffer_size(4 << 20);
    socket.set_nonblocking(true)?;
    socket.bind(&std::net::SocketAddr::from(([0, 0, 0, 0], port)).into())?;
    let socket = tokio::net::UdpSocket::from_std(socket.into())?;

    {
        let _one = e.command.lock().await;
        let s = e.snapshot();
        let started = match s.mode {
            Mode::Webcam | Mode::Computer => { let _ = c.webcam_stop().await; c.webcam_start(s.webcam.res, s.webcam.lens, port).await }
            Mode::Record => { let _ = c.preview_stop().await; c.preview_start(port).await }
        };
        started.map_err(|x| bad(x.to_string()))?;
    }

    let (mut packet, mut got, mut watched, mut demux) = (vec![0; 65_536], false, Instant::now(), Demux::default());
    while let Ok(r) = tokio::time::timeout(Duration::from_secs(4), socket.recv_from(&mut packet)).await {
        let Ok((n, who)) = r else { continue };
        if who.ip() != from { continue; } // only the camera may send pictures
        if e.needs_video() { watched = Instant::now(); }
        if watched.elapsed() > UNWATCHED {
            let _one = e.command.lock().await;
            let _ = match e.snapshot().mode { Mode::Webcam | Mode::Computer => c.webcam_stop().await, Mode::Record => c.preview_stop().await };
            break;
        }
        if !e.save_packet(&packet[..n]) { e.finish_local().await; }
        for f in demux.push(&packet[..n]) {
            let _ = e.frames.send(Arc::new(f));
            if !std::mem::replace(&mut got, true) { e.edit(|s| { s.preview_live = true; s.video_error = None; }); }
        }
    }
    Ok(got)
}
