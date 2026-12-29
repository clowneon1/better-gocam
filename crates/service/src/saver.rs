//! Records the live webcam stream to this computer, exactly as it arrives, so it costs almost no work.
//! It is written as .ts, which stays playable after a crash, and repacked as .mp4 at the end.

use crate::{copy::free_name, preview::ffmpeg};
use bytes::Bytes;
use std::{path::{Path, PathBuf}, process::Stdio, time::Instant};
use tokio::{io::AsyncWriteExt, sync::mpsc, task::JoinHandle};

pub struct Saver { pub since: Instant, to: mpsc::Sender<Bytes>, file: JoinHandle<std::io::Result<PathBuf>> }
impl Saver {
    pub async fn start(dir: &Path) -> Result<Self, String> {
        let bad = |e: std::io::Error| format!("Could not record to {}: {e}", dir.display());
        tokio::fs::create_dir_all(dir).await.map_err(bad)?;
        let path = free_name(dir, &format!("GoCam {}.ts", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")));
        let f = tokio::fs::File::create(&path).await.map_err(bad)?;
        // Room for several seconds, in case the disk is slow for a moment.
        let (to, mut from) = mpsc::channel::<Bytes>(8192);
        let file = tokio::spawn(async move {
            let mut f = tokio::io::BufWriter::with_capacity(256 << 10, f);
            while let Some(b) = from.recv().await { f.write_all(&b).await?; }
            f.flush().await?;
            f.get_ref().sync_all().await?;
            Ok(path)
        });
        Ok(Self { since: Instant::now(), to, file })
    }
    /// False once the file can no longer be written, for example on a full disk.
    pub fn add(&self, packet: &[u8]) -> bool { !matches!(self.to.try_send(Bytes::copy_from_slice(packet)), Err(mpsc::error::TrySendError::Closed(_))) }

    /// Closes the file and returns the finished recording.
    pub async fn finish(self) -> Result<PathBuf, String> {
        drop(self.to);
        let ts = self.file.await.map_err(|e| e.to_string())?.map_err(|e| format!("The recording stopped early because it could not be written: {e}"))?;
        if tokio::fs::metadata(&ts).await.map_or(0, |m| m.len()) == 0 {
            let _ = tokio::fs::remove_file(&ts).await;
            return Err("The camera sent no picture, so nothing was recorded.".into());
        }
        Ok(repack(&ts).await.unwrap_or(ts))
    }
}

/// Moves the same picture and sound into an .mp4. Keeps the .ts if that does not work.
async fn repack(ts: &Path) -> Option<PathBuf> {
    let mp4 = free_name(ts.parent()?, &ts.with_extension("mp4").file_name()?.to_string_lossy());
    let (from, to) = (ts.to_path_buf(), mp4.clone());
    match tokio::task::spawn_blocking(move || crate::mp4::repack(&from, &to)).await {
        Ok(Ok(())) => { let _ = tokio::fs::remove_file(ts).await; return Some(mp4); }
        r => { eprintln!("could not make the .mp4: {r:?}"); let _ = tokio::fs::remove_file(&mp4).await; }
    }
    // A stream our own code does not understand: FFmpeg may, if this computer has it.
    let mut cmd = tokio::process::Command::new(ffmpeg());
    cmd.args(["-loglevel", "error", "-n", "-i"]).arg(ts).args(["-map", "0:v:0", "-map", "0:a:0?", "-c", "copy", "-movflags", "+faststart"]).arg(&mp4)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // no console window
    let done = cmd.status().await.is_ok_and(|s| s.success()) && tokio::fs::metadata(&mp4).await.is_ok_and(|m| m.len() > 0);
    let _ = tokio::fs::remove_file(if done { ts } else { &mp4 }).await;
    done.then_some(mp4)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn keeps_the_raw_file_when_it_cannot_be_repacked() {
        let d = tempfile::tempdir().unwrap();
        let s = Saver::start(d.path()).await.unwrap();
        assert!(s.add(b"not a video"));
        let f = s.finish().await.unwrap();
        assert_eq!((f.extension().unwrap().to_str(), std::fs::read(&f).unwrap()), (Some("ts"), b"not a video".to_vec()));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
    #[tokio::test]
    async fn an_empty_recording_leaves_no_file() {
        let d = tempfile::tempdir().unwrap();
        assert!(Saver::start(d.path()).await.unwrap().finish().await.is_err());
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
    }
    #[tokio::test]
    async fn an_unusable_folder_is_explained() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("file"), "x").unwrap();
        assert!(Saver::start(&d.path().join("file")).await.err().unwrap().contains("Could not record"));
    }
}
