use crate::Copy;
use camera::{Client, FileRef};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const TRIES: u32 = 6;

/// Copies files one by one. Nothing is ever removed from the camera or overwritten here.
pub async fn all(c: &Client, files: &[FileRef], dir: &Path, report: impl Fn(Copy)) -> Result<usize, String> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    for (i, f) in files.iter().enumerate() {
        let tell = |part: f64| report(Copy { name: f.name.clone(), percent: ((i as f64 + part) / files.len() as f64 * 100.0).min(99.0) as u8, files: files.len(), ..Default::default() });
        tell(0.0);
        one(c, f, dir, tell).await?;
    }
    Ok(files.len())
}

async fn one(c: &Client, f: &FileRef, dir: &Path, tell: impl Fn(f64)) -> Result<PathBuf, String> {
    let disk = |e: std::io::Error| format!("Could not save {}: {e}", f.name);
    if !f.is_safe() { return Err("The camera reported an unusable file name.".into()); }
    let part = dir.join(format!("{}.part", f.name));
    let mut out = tokio::fs::File::create(&part).await.map_err(disk)?;
    let (mut have, mut total, mut tries) = (0u64, None::<u64>, 0);
    let mut shown = Instant::now();
    loop {
        if total == Some(have) { break; }
        if tries == TRIES {
            drop(out);
            let _ = tokio::fs::remove_file(&part).await;
            return Err(format!("Copying {} was interrupted. It is still on the camera.", f.name));
        }
        if tries > 0 { tokio::time::sleep(Duration::from_millis(300 * tries as u64)).await; }
        tries += 1;
        let Ok(mut r) = c.open(f, have).await else { continue };
        if have > 0 && r.status().as_u16() != 206 {
            // The camera ignored the resume point, so start this file again.
            use tokio::io::AsyncSeekExt;
            out.set_len(0).await.map_err(disk)?;
            out.rewind().await.map_err(disk)?;
            have = 0;
        }
        let Some(len) = r.content_length() else { continue };
        total = Some(have + len);
        while let Ok(Ok(Some(b))) = tokio::time::timeout(Duration::from_secs(20), r.chunk()).await {
            out.write_all(&b).await.map_err(disk)?;
            have += b.len() as u64;
            tries = 1; // progress was made
            if shown.elapsed() > Duration::from_millis(200) { shown = Instant::now(); tell(have as f64 / total.unwrap().max(1) as f64); }
        }
    }
    out.flush().await.map_err(disk)?;
    out.sync_all().await.map_err(disk)?;
    drop(out);
    let to = free_name(dir, &f.name);
    tokio::fs::rename(&part, &to).await.map_err(disk)?;
    Ok(to)
}

/// "GX010001.MP4", or "GX010001 (2).MP4" if that name is taken.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() { return first; }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_reuses_a_name() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(free_name(d.path(), "A.MP4"), d.path().join("A.MP4"));
        std::fs::write(d.path().join("A.MP4"), "x").unwrap();
        std::fs::write(d.path().join("A (2).MP4"), "x").unwrap();
        assert_eq!(free_name(d.path(), "A.MP4"), d.path().join("A (3).MP4"));
    }
}
