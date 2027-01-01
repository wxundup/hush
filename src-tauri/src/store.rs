//! Settings on disk. Written to a temporary file first, so a crash can never leave half a file behind.
use hush_camera::{live::Setup, look::Look};
use hush_engine::settings::{Devices, Sound};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    /// `theme` is how bright the panels are, `color` which set of colors.
    pub theme: String, pub color: String, pub close_to_tray: bool, pub start_hidden: bool, pub preset: String, pub tray_hint: bool, pub welcomed: bool,
    pub mute_key: String, pub toggle_key: String, pub voice_key: String, pub record_key: String, pub replay_key: String, pub stop_key: String, pub cover_key: String, pub look_key: String, pub blur_key: String,
    /// "open", "talk" (push to talk) or "mute" (push to mute). The key for it is watched, never taken from the game.
    pub talk: String, pub talk_key: String, pub talk_release: f32,
    pub cues: bool, pub remind: bool, pub hear_sounds: bool, pub sound_volume: f32,
    /// Whether Hush looks for a newer version by itself.
    pub updates: bool,
    /// Whether scripts and other programs on this PC may see the camera and change settings.
    pub tools: bool,
}
impl Default for Prefs {
    fn default() -> Self { Self { theme: "system".into(), color: "orange".into(), close_to_tray: true, start_hidden: true, preset: "studio".into(), tray_hint: false, welcomed: false,
        mute_key: String::new(), toggle_key: String::new(), voice_key: String::new(), record_key: String::new(), replay_key: String::new(), stop_key: String::new(), cover_key: String::new(), look_key: String::new(), blur_key: String::new(),
        talk: "open".into(), talk_key: String::new(), talk_release: 200.0, cues: false, remind: false, hear_sounds: true, sound_volume: 0.0, updates: true, tools: false } }
}
/// One soundboard sound. Its file is a copy inside Hush's own folder, so moving the original breaks nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip { pub id: String, pub name: String, pub file: String, pub gain: f32, pub key: String }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserPreset { pub id: String, pub name: String, pub sound: Sound }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserLook { pub id: String, pub name: String, pub look: Look }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved { pub on: bool, pub sound: Sound, pub devices: Devices, pub prefs: Prefs, pub presets: Vec<UserPreset>, pub sounds: Vec<Clip>, pub voice: Option<Vec<f32>>, pub camera: Setup, pub looks: Vec<UserLook> }
impl Default for Saved { fn default() -> Self { Self { on: true, sound: Default::default(), devices: Default::default(), prefs: Default::default(), presets: vec![], sounds: vec![], voice: None, camera: Default::default(), looks: vec![] } } }

pub struct Store { path: PathBuf, last: Option<Saved> }
impl Store {
    pub fn open(dir: &Path) -> (Self, Saved) {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("settings.json");
        let saved = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                // Keep the unreadable file for rescue instead of overwriting it with defaults.
                log::error!("settings unreadable, starting fresh: {e}");
                let _ = std::fs::rename(&path, dir.join("settings.broken.json"));
                Saved::default()
            }),
            Err(_) => Saved::default(),
        };
        (Self { path, last: None }, saved)
    }
    pub fn write(&mut self, s: &Saved) {
        if self.last.as_ref() == Some(s) { return; }
        let tmp = self.path.with_extension("tmp");
        let r = serde_json::to_vec_pretty(s).map_err(std::io::Error::other).and_then(|b| std::fs::write(&tmp, b)).and_then(|_| std::fs::rename(&tmp, &self.path));
        match r { Ok(_) => self.last = Some(s.clone()), Err(e) => log::error!("could not save settings: {e}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn survives_damage_and_old_files() {
        let d = std::env::temp_dir().join(format!("hush-test-{}", std::process::id()));
        let (mut s, mut v) = Store::open(&d);
        v.prefs.preset = "mine".into(); v.sound.noise.amount = 0.33; s.write(&v);
        assert_eq!(Store::open(&d).1, v);
        // A file from an older version is missing fields; the rest must still load.
        std::fs::write(d.join("settings.json"), r#"{"sound":{"noise":{"amount":0.5}},"extra":1}"#).unwrap();
        let old = Store::open(&d).1; assert_eq!(old.sound.noise.amount, 0.5); assert!(old.sound.room.on); assert_eq!(old.camera, Setup::default());
        std::fs::write(d.join("settings.json"), "{broken").unwrap();
        assert_eq!(Store::open(&d).1, Saved::default()); assert!(d.join("settings.broken.json").exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
