use crate::Engine;
use bytes::Bytes;
use camera::Client;
use std::{net::IpAddr, path::PathBuf, process::Stdio, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Cuts a stream of JPEG pictures into single pictures.
#[derive(Default)]
pub struct JpegSplitter { buf: Vec<u8>, scanned: usize }
impl JpegSplitter {
    pub fn push(&mut self, data: &[u8]) -> Vec<Bytes> {
        self.buf.extend_from_slice(data);
        let mut out = vec![];
        loop {
            let Some(start) = find(&self.buf, 0, 0xD8) else {
                // Keep a last 0xFF: it may be the first half of a start marker.
                let keep = self.buf.last() == Some(&0xFF);
                self.buf.clear();
                if keep { self.buf.push(0xFF); }
                self.scanned = 0;
                return out;
            };
            if start > 0 { self.buf.drain(..start); self.scanned = 0; }
            let Some(end) = find(&self.buf, self.scanned.max(2), 0xD9) else {
                self.scanned = self.buf.len().saturating_sub(1);
                if self.buf.len() > 20_000_000 { self.buf.clear(); self.scanned = 0; }
                return out;
            };
            out.push(Bytes::from(self.buf.drain(..end + 2).collect::<Vec<_>>()));
            self.scanned = 0;
        }
    }
}
fn find(b: &[u8], from: usize, mark: u8) -> Option<usize> { b.get(from..)?.windows(2).position(|w| w == [0xFF, mark]).map(|i| i + from) }

/// FFMPEG, then a copy beside the app, then the usual places.
pub fn ffmpeg() -> PathBuf {
    if let Ok(p) = std::env::var("FFMPEG") { return p.into(); }
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(name)));
    beside.into_iter().chain(["/opt/homebrew/bin/ffmpeg".into(), "/usr/local/bin/ffmpeg".into()]).find(|p| p.exists()).unwrap_or_else(|| name.into())
}

/// Keeps the live picture running, and restarts it if the camera stops sending.
pub async fn run(e: Arc<Engine>, c: Client) {
    let mut wait = 1;
    loop {
        let worked = once(&e, &c).await.unwrap_or(false);
        e.edit(|s| s.preview_live = false);
        wait = if worked { 1 } else { (wait * 2).min(15) };
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

async fn once(e: &Arc<Engine>, c: &Client) -> std::io::Result<bool> {
    let bad = std::io::Error::other::<String>;
    let from: IpAddr = c.host().parse().map_err(|_| bad("address".into()))?;
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::DGRAM, None)?;
    let _ = socket.set_recv_buffer_size(4 << 20);
    socket.set_nonblocking(true)?;
    socket.bind(&std::net::SocketAddr::from(([0, 0, 0, 0], e.config.preview_port)).into())?;
    let socket = tokio::net::UdpSocket::from_std(socket.into())?;

    let mut cmd = tokio::process::Command::new(ffmpeg());
    cmd.args("-loglevel error -fflags nobuffer -flags low_delay -probesize 200000 -analyzeduration 300000 -f mpegts -i pipe:0 -an -c:v mjpeg -q:v 4 -f image2pipe pipe:1".split(' '))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // no console window
    let mut child = cmd.spawn()?;
    let (mut to, mut out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());

    let _ = c.preview_stop().await;
    c.preview_start(e.config.preview_port).await.map_err(|x| bad(x.to_string()))?;

    let e2 = e.clone();
    let reader = tokio::spawn(async move {
        let (mut split, mut buf) = (JpegSplitter::default(), vec![0; 64 << 10]);
        while let Ok(n) = out.read(&mut buf).await {
            if n == 0 { break; }
            for f in split.push(&buf[..n]) { e2.frames.send_replace(Some(f)); e2.edit(|s| s.preview_live = true); }
        }
    });
    let (mut packet, mut got) = (vec![0; 65_536], false);
    while let Ok(r) = tokio::time::timeout(Duration::from_secs(4), socket.recv_from(&mut packet)).await {
        let Ok((n, who)) = r else { continue };
        if who.ip() != from { continue; } // only the camera may send pictures
        got = true;
        if to.write_all(&packet[..n]).await.is_err() { break; }
    }
    reader.abort();
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_pictures_however_the_bytes_arrive() {
        let pic = |n: u8| [&[0xFF, 0xD8][..], &[n; 50], &[0xFF, 0x00, n], &[0xFF, 0xD9]].concat();
        let stream = [vec![9, 9], pic(1), pic(2), pic(3)].concat();
        for size in [1, 2, 7, 53, 500] {
            let mut s = JpegSplitter::default();
            let got: Vec<_> = stream.chunks(size).flat_map(|c| s.push(c)).collect();
            assert_eq!(got, vec![pic(1), pic(2), pic(3)], "chunk size {size}");
        }
    }
}
