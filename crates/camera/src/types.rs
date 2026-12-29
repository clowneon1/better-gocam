use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Setting numbers from the Open GoPro spec.
pub mod id {
    pub const RESOLUTION: i64 = 2;
    pub const FPS: i64 = 3;
    pub const ASPECT: i64 = 108;
    pub const LENS: i64 = 121;
    pub const ANTI_FLICKER: i64 = 134;
    pub const MAX_LENS: i64 = 190;
    /// Follows the webcam start command; it cannot be set directly.
    pub const WEBCAM_LENS: i64 = 43;
}

#[derive(Debug, Clone, Deserialize)]
pub struct Info {
    pub model_name: String,
    pub firmware_version: String,
}
impl Info {
    /// HERO9 to HERO11 know fewer commands. Most of them do not even say what they are, so the name is only "GoPro".
    pub fn older(&self) -> bool { self.model_name == "GoPro" || ["HERO9", "HERO10", "HERO11"].iter().any(|m| self.model_name.starts_with(m)) }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct State {
    pub status: HashMap<String, Value>,
    pub settings: HashMap<String, Value>,
}
impl State {
    pub fn stat(&self, id: i64) -> i64 {
        self.status.get(&id.to_string()).and_then(Value::as_i64).unwrap_or(0)
    }
    pub fn setting(&self, id: i64) -> Option<i64> {
        self.settings.get(&id.to_string()).and_then(Value::as_i64)
    }
    pub fn busy(&self) -> bool { self.stat(8) != 0 }
    pub fn recording(&self) -> bool { self.stat(10) != 0 }
    pub fn hot(&self) -> bool { self.stat(6) != 0 }
    pub fn preset(&self) -> i64 { self.stat(97) }
    pub fn group(&self) -> i64 { self.stat(96) }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub id: i64,
    #[serde(alias = "display_name")]
    pub name: String,
}
#[derive(Deserialize, Default)]
pub(crate) struct WebcamReply { #[serde(default)] pub status: i64, #[serde(default)] pub error: i64 }
#[derive(Deserialize)]
pub(crate) struct Rejection {
    pub error: i64,
    #[serde(default)]
    pub supported_options: Vec<Choice>,
    #[serde(default)]
    pub available_options: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preset {
    pub id: i64,
    /// "video", "photo" or "timelapse"
    pub group: String,
    pub name: String,
    /// The headline settings, in the camera's own order.
    pub captions: Vec<(i64, i64)>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PresetFile { preset_group_array: Vec<RawGroup> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGroup { id: String, #[serde(default)] preset_array: Vec<RawPreset> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPreset {
    id: i64,
    title_id: String,
    title_number: Option<i64>,
    #[serde(default)]
    custom_name: Option<String>,
    #[serde(default)]
    setting_array: Vec<RawSetting>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSetting { id: i64, value: i64, #[serde(default)] is_caption: bool }

impl PresetFile {
    pub fn flatten(self) -> Vec<Preset> {
        self.preset_group_array.into_iter().flat_map(|g| {
            let group = g.id.trim_start_matches("PRESET_GROUP_ID_").to_lowercase();
            g.preset_array.into_iter().map(move |p| Preset {
                id: p.id,
                group: group.clone(),
                name: p.custom_name.filter(|n| !n.is_empty()).unwrap_or_else(|| title(&p.title_id, p.title_number)),
                captions: p.setting_array.iter().filter(|s| s.is_caption).map(|s| (s.id, s.value)).collect(),
            })
        }).collect()
    }
}
/// PRESET_TITLE_STAR_TRAIL -> "Star trail"
fn title(raw: &str, n: Option<i64>) -> String {
    let words = raw.trim_start_matches("PRESET_TITLE_").replace('_', " ").to_lowercase();
    let mut c = words.chars();
    let name = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    match n { Some(n) => format!("{name} {n}"), None => name }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LastCaptured { pub folder: String, pub file: String }

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Clock { pub date: String, pub time: String, #[serde(default)] pub tzone: i64, #[serde(default)] pub dst: i64 }

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MediaList { #[serde(default)] pub media: Vec<MediaDir> }
#[derive(Debug, Clone, Deserialize)]
pub struct MediaDir { pub d: String, #[serde(default)] pub fs: Vec<MediaItem> }
#[derive(Debug, Clone, Deserialize)]
pub struct MediaItem {
    pub n: String,
    #[serde(default)] pub s: String,
    /// Set for bursts and other groups, with the first and last number and any missing ones.
    pub g: Option<String>,
    pub b: Option<String>,
    pub l: Option<String>,
    #[serde(default)] pub m: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    macro_rules! real { ($f:literal) => { include_str!(concat!("../../../fixtures/hero12/", $f)) } }

    #[test]
    fn reads_real_state() {
        let s: State = serde_json::from_str(real!("state.json")).unwrap();
        assert_eq!((s.setting(id::RESOLUTION), s.setting(id::ANTI_FLICKER), s.preset()), (Some(9), Some(3), 8));
        assert!(!s.recording() && !s.busy() && !s.hot());
        assert_eq!(s.stat(35), 47377);
    }
    #[test]
    fn reads_real_presets() {
        let p = serde_json::from_str::<PresetFile>(real!("presets.json")).unwrap().flatten();
        assert_eq!(p.len(), 13);
        assert_eq!((p[0].id, p[0].name.as_str(), p[0].group.as_str()), (8, "Custom 2", "video"));
        assert_eq!(p[3].name, "Video");
        assert_eq!(p[3].captions, vec![(108, 1), (2, 100), (3, 9), (121, 0)]);
        assert!(p.iter().any(|x| x.group == "timelapse" && x.name == "Star trail"));
    }
}
