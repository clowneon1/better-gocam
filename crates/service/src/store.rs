//! Remembers the user's choices between starts, and keeps the filters they added.
use crate::Webcam;
use look::{parse_cube, Look, Table, View};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}, sync::Mutex};

/// A preset the user saved: every color choice, the lens, and the position (missing in the oldest ones).
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Preset { pub name: String, #[serde(default)] pub look: Look, pub lens: i64, #[serde(default)] pub view: Option<View> }

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved { pub webcam: Webcam, pub look: Look, pub auto_copy: bool, pub gpu: bool, pub presets: Vec<Preset>, pub view: View, pub hotkeys: bool }
impl Default for Saved { fn default() -> Self { Self { webcam: Default::default(), look: Default::default(), auto_copy: true, gpu: true, presets: vec![], view: Default::default(), hotkeys: false } } }

/// Without a folder nothing is kept, which is what tests want.
pub struct Store { dir: Option<PathBuf>, writing: Mutex<()> }
impl Store {
    pub fn new(dir: Option<PathBuf>) -> Self { Self { dir, writing: Mutex::new(()) } }
    /// A missing or damaged file means a fresh start, never a failed one.
    pub fn load(&self) -> Saved {
        let read = |d: &PathBuf| serde_json::from_slice(&fs::read(d.join("settings.json")).ok()?).ok();
        let mut s: Saved = self.dir.as_ref().and_then(read).unwrap_or_default();
        s.webcam = s.webcam.clean();
        s.look = s.look.clean();
        s.view = s.view.clean();
        for p in &mut s.presets { p.view = p.view.map(View::clean); p.look = p.look.clone().clean(); p.lens = Webcam { lens: p.lens, ..Default::default() }.clean().lens; }
        s
    }
    pub fn save(&self, s: &Saved) -> std::io::Result<()> {
        let Some(d) = &self.dir else { return Ok(()) };
        let _one = self.writing.lock().unwrap();
        fs::create_dir_all(d)?;
        // Written beside it first, so a crash cannot leave half a file.
        let new = d.join("settings.new");
        fs::write(&new, serde_json::to_vec_pretty(s)?)?;
        fs::rename(new, d.join("settings.json"))
    }
    fn filters(&self) -> Option<PathBuf> { self.dir.as_ref().map(|d| d.join("filters")) }
    pub fn list(&self) -> Vec<String> {
        let files = self.filters().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path());
        let mut n: Vec<String> = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cube"))).filter_map(|p| p.file_stem()?.to_str().map(Into::into)).collect();
        n.sort_by_key(|n| n.to_lowercase());
        n
    }
    pub fn open(&self, name: &str) -> Result<Table, String> {
        // Only names from the list, so nothing outside the folder can be read.
        let dir = self.filters().filter(|_| self.list().iter().any(|n| n == name)).ok_or("That filter is no longer there.")?;
        parse_cube(&fs::read_to_string(dir.join(format!("{name}.cube"))).map_err(|_| "The filter file could not be read.")?)
    }
    pub fn remove(&self, name: &str) -> Result<(), String> {
        let dir = self.filters().filter(|_| self.list().iter().any(|n| n == name)).ok_or("That filter is no longer there.")?;
        fs::remove_file(dir.join(format!("{name}.cube"))).map_err(|e| format!("The filter could not be deleted: {e}"))
    }
    /// Checks a filter file and keeps a copy. Gives the name it got.
    pub fn add(&self, file: &str, text: &str) -> Result<String, String> {
        parse_cube(text)?;
        let dir = self.filters().ok_or("Filters cannot be kept here.")?;
        let stem = Path::new(file).file_stem().and_then(|n| n.to_str()).unwrap_or_default();
        let safe: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { ' ' }).take(60).collect();
        let base = match safe.trim() { "" => "My filter", s => s };
        let mut name = base.to_string();
        for i in 2.. {
            match fs::read_to_string(dir.join(format!("{name}.cube"))) { Ok(old) if old != text => name = format!("{base} {i}"), _ => break }
        }
        fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join(format!("{name}.cube")), text)).map_err(|e| format!("The filter could not be saved: {e}"))?;
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CUBE: &str = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
    fn store() -> (tempfile::TempDir, Store) { let d = tempfile::tempdir().unwrap(); let s = Store::new(Some(d.path().join("new"))); (d, s) }

    #[test]
    fn starts_with_the_linear_lens_and_remembers_changes() {
        let (_d, s) = store();
        assert_eq!((s.load(), s.load().webcam), (Saved::default(), Webcam { lens: 4, res: 12 }));
        let mine = Saved { webcam: Webcam { lens: 2, res: 7 }, look: Look { warm: 0.3, filter: "grayscale".into(), ..Default::default() }, auto_copy: false, gpu: false, presets: vec![Preset { name: "Evening".into(), look: Look { exp: 0.2, ..Default::default() }, lens: 0, view: Some(View { zoom: 1.5, ..Default::default() }) }], view: View { mirror: true, ..Default::default() }, hotkeys: true };
        s.save(&mine).unwrap();
        s.save(&mine).unwrap();
        assert_eq!(s.load(), mine);
    }
    #[test]
    fn damaged_or_strange_files_do_not_stop_the_app() {
        let (_d, s) = store();
        s.save(&Saved::default()).unwrap();
        let f = s.dir.as_ref().unwrap().join("settings.json");
        fs::write(&f, "{ half a fi").unwrap();
        assert_eq!(s.load(), Saved::default());
        fs::write(&f, r#"{"webcam":{"lens":99,"res":1},"look":{"exp":50},"presets":[{"name":"Odd","look":{"warm":9},"lens":77}],"view":{"zoom":99}}"#).unwrap();
        let l = s.load();
        assert_eq!((l.webcam, l.look.exp, l.auto_copy, l.gpu), (Webcam::default(), 1., true, true));
        assert_eq!((l.presets[0].look.warm, l.presets[0].lens, l.presets[0].view, l.view.zoom), (1., 4, None, 4.));
    }
    #[test]
    fn keeps_filters_under_safe_names() {
        let (d, s) = store();
        assert_eq!(s.add("../../My look!.cube", CUBE).unwrap(), "My look");
        assert_eq!(s.add("My look.cube", CUBE).unwrap(), "My look", "the same file again is not a second filter");
        assert_eq!(s.add("My look.cube", &CUBE.replace("1 1 1", "1 1 0.9")).unwrap(), "My look 2");
        assert_eq!(s.add("???.cube", CUBE).unwrap(), "My filter");
        assert_eq!(s.list(), ["My filter", "My look", "My look 2"]);
        assert_eq!(s.open("My look").unwrap().n, 2);
        assert!(s.add("x.cube", "nonsense").is_err() && s.list().len() == 3);
        fs::write(d.path().join("secret.cube"), CUBE).unwrap();
        assert!(s.open("../../secret").is_err());
        assert!(s.remove("../../secret").is_err() && d.path().join("secret.cube").exists(), "nothing outside the folder is deleted");
        s.remove("My look").unwrap();
        assert_eq!(s.list(), ["My filter", "My look 2"]);
        assert!(s.remove("My look").unwrap_err().contains("no longer there"));
        assert!(Store::new(None).add("a", CUBE).is_err());
    }
}
