//! Small persisted UI preferences (currently page-turn sound on/off).

use std::fs;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    sound_enabled: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            sound_enabled: true,
        }
    }
}

impl Preferences {
    pub fn load(path: &Path) -> Self {
        let mut preferences = Self::default();
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                if key.trim() == "sound_enabled" {
                    match value.trim() {
                        "false" | "0" | "off" => preferences.sound_enabled = false,
                        "true" | "1" | "on" => preferences.sound_enabled = true,
                        _ => {}
                    }
                }
            }
        }
        preferences
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, format!("sound_enabled={}\n", self.sound_enabled))
    }

    pub fn sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    pub fn set_sound_enabled(&mut self, enabled: bool) {
        self.sound_enabled = enabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("pustaka-{name}-{nanos}.txt"))
    }

    #[test]
    fn sound_is_enabled_by_default() {
        assert!(Preferences::default().sound_enabled());
    }

    #[test]
    fn round_trips_sound_preference() {
        let path = temp_path("prefs");
        let mut preferences = Preferences::default();
        preferences.set_sound_enabled(false);
        preferences.save(&path).expect("save preferences");

        let loaded = Preferences::load(&path);
        assert!(!loaded.sound_enabled());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn ignores_malformed_preferences() {
        let path = temp_path("prefs-bad");
        fs::write(&path, "sound_enabled=maybe\nother=1\n").expect("write preferences");
        assert!(Preferences::load(&path).sound_enabled());
        let _ = fs::remove_file(path);
    }
}
