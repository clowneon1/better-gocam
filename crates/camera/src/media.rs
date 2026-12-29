use crate::{LastCaptured, MediaList};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileRef { pub dir: String, pub name: String }
impl FileRef {
    pub fn new(dir: &str, name: &str) -> Self { Self { dir: dir.into(), name: name.into() } }
    /// Names come from the camera and become file paths here, so allow only plain names.
    pub fn is_safe(&self) -> bool {
        [&self.dir, &self.name].iter().all(|s| {
            !s.is_empty() && !s.starts_with('.') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
        })
    }
}

/// The newest capture, for cameras that cannot say it themselves. Goes by the number in the name, which always counts up.
/// The camera's clock is no help: it starts over when the battery was out.
pub fn newest(list: &MediaList) -> Option<LastCaptured> {
    let number = |name: &str| { let stem = name.split('.').next()?; stem.get(stem.len().checked_sub(4)?..)?.parse::<u32>().ok() };
    list.media.iter().flat_map(|d| d.fs.iter().map(move |f| (d, f)))
        .filter_map(|(d, f)| Some(((&d.d, f.l.as_ref().and_then(|l| l.parse().ok()).or_else(|| number(&f.n))?), f)))
        .max_by_key(|(at, _)| *at).map(|((dir, _), f)| LastCaptured { folder: dir.clone(), file: f.n.clone() })
}

/// Every file that belongs to one capture. Long videos are split into chapters
/// (GX010042, GX020042...), and bursts are listed only by their first photo.
pub fn files_for(list: &MediaList, dir: &str, file: &str) -> Vec<FileRef> {
    let just_this = || vec![FileRef::new(dir, file)];
    let Some(folder) = list.media.iter().find(|m| m.d == dir) else { return just_this() };
    if let Some(item) = folder.fs.iter().find(|f| f.n == file) {
        if let (Some(_), Some(Ok(b)), Some(Ok(l))) = (&item.g, item.b.as_ref().map(|v| v.parse::<u32>()), item.l.as_ref().map(|v| v.parse::<u32>())) {
            if file.len() == 12 && file.is_ascii() && l >= b && l - b < 10_000 {
                return (b..=l).filter(|n| !item.m.contains(&n.to_string())).map(|n| FileRef::new(dir, &format!("{}{n:04}{}", &file[..4], &file[8..]))).collect();
            }
        }
    }
    let is_chapter = |n: &str| n.len() == 12 && n.is_ascii() && n[..1] == *"G" && n[2..4].parse::<u8>().is_ok() && n[8..].eq_ignore_ascii_case(".mp4");
    if !is_chapter(file) { return just_this() }
    let mut out: Vec<_> = folder.fs.iter().filter(|f| is_chapter(&f.n) && f.n[..2] == file[..2] && f.n[4..8] == file[4..8]).map(|f| FileRef::new(dir, &f.n)).collect();
    if out.is_empty() { return just_this() }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(json: &str) -> MediaList { serde_json::from_str(json).unwrap() }
    fn names(v: Vec<FileRef>) -> Vec<String> { v.into_iter().map(|f| f.name).collect() }

    #[test]
    fn finds_the_newest_capture_by_its_number() {
        let newest = |json: &str| newest(&list(json)).map(|l| (l.folder, l.file));
        let is = |d: &str, f: &str| Some((d.to_string(), f.to_string()));
        assert_eq!(newest(include_str!("../../../fixtures/hero12/media.json")), is("100GOPRO", "GX011983.MP4"));
        // Neither the order nor a wrong clock matters.
        assert_eq!(newest(r#"{"media":[{"d":"100GOPRO","fs":[{"n":"GX010043.MP4","cre":"1"},{"n":"GX010042.MP4","cre":"99"}]}]}"#), is("100GOPRO", "GX010043.MP4"));
        // After 9999 the camera goes on in a new folder.
        assert_eq!(newest(r#"{"media":[{"d":"101GOPRO","fs":[{"n":"GOPR0001.JPG"}]},{"d":"100GOPRO","fs":[{"n":"GX019999.MP4"}]}]}"#), is("101GOPRO", "GOPR0001.JPG"));
        // A burst is listed by its first photo, but ends later.
        assert_eq!(newest(r#"{"media":[{"d":"100GOPRO","fs":[{"n":"G0010010.JPG","g":"1","b":"10","l":"39","m":[]},{"n":"GOPR0009.JPG"}]}]}"#), is("100GOPRO", "G0010010.JPG"));
        assert_eq!(newest(r#"{"media":[{"d":"100GOPRO","fs":[{"n":"x"},{"n":"odd.name"}]}]}"#), None);
        assert_eq!(newest(r#"{"media":[]}"#), None);
    }
    #[test]
    fn collects_all_chapters_of_a_long_video() {
        let l = list(r#"{"media":[{"d":"100GOPRO","fs":[{"n":"GX020042.MP4","s":"1"},{"n":"GX010042.MP4","s":"1"},{"n":"GX010043.MP4","s":"1"}]}]}"#);
        assert_eq!(names(files_for(&l, "100GOPRO", "GX010042.MP4")), ["GX010042.MP4", "GX020042.MP4"]);
    }
    #[test]
    fn expands_the_real_burst() {
        let l = list(include_str!("../../../fixtures/hero12/media.json"));
        let f = names(files_for(&l, "100GOPRO", "G0011923.JPG"));
        assert_eq!((f.len(), f[0].as_str(), f[29].as_str()), (30, "G0011923.JPG", "G0011952.JPG"));
        assert_eq!(names(files_for(&l, "100GOPRO", "GX011983.MP4")), ["GX011983.MP4"]);
    }
    #[test]
    fn skips_missing_burst_photos_and_survives_unknown_files() {
        let l = list(r#"{"media":[{"d":"D","fs":[{"n":"G0010001.JPG","g":"1","b":"1","l":"3","m":["2"]}]}]}"#);
        assert_eq!(names(files_for(&l, "D", "G0010001.JPG")), ["G0010001.JPG", "G0010003.JPG"]);
        assert_eq!(names(files_for(&l, "X", "a.JPG")), ["a.JPG"]);
        assert_eq!(names(files_for(&l, "D", "é.MP4")), ["é.MP4"]);
    }
    #[test]
    fn rejects_names_that_could_escape_the_folder() {
        for bad in ["../x.MP4", "a/b", "a\\b", "", ".hidden", "C:x"] { assert!(!FileRef::new("100GOPRO", bad).is_safe(), "{bad}"); }
        assert!(FileRef::new("100GOPRO", "GX011983.MP4").is_safe());
    }
}
