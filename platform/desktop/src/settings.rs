//! Small persisted UI preferences: page-turn sound and window geometry.

use std::fs;
use std::io;
use std::path::Path;

/// Screen position and size of the app window in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    sound_enabled: bool,
    /// Page-turn sound volume as a percentage (0-100). Defaults to 70 so
    /// flip sounds are softer than full volume out of the box.
    sound_volume: u8,
    window_geometry: Option<WindowGeometry>,
}

pub const DEFAULT_SOUND_VOLUME: u8 = 70;

impl Default for Preferences {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            sound_volume: DEFAULT_SOUND_VOLUME,
            window_geometry: None,
        }
    }
}

impl Preferences {
    pub fn load(path: &Path) -> Self {
        let mut preferences = Self::default();
        let mut x = None;
        let mut y = None;
        let mut width = None;
        let mut height = None;
        if let Ok(contents) = fs::read_to_string(path) {
            for line in contents.lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                match key.trim() {
                    "sound_enabled" => match value.trim() {
                        "false" | "0" | "off" => preferences.sound_enabled = false,
                        "true" | "1" | "on" => preferences.sound_enabled = true,
                        _ => {}
                    },
                    "sound-volume" | "sound_volume" => {
                        if let Ok(volume) = value.trim().parse::<u16>() {
                            preferences.sound_volume = volume.min(100) as u8;
                        }
                    }
                    "window_x" => x = value.trim().parse::<i32>().ok(),
                    "window_y" => y = value.trim().parse::<i32>().ok(),
                    "window_width" => width = value.trim().parse::<u32>().ok(),
                    "window_height" => height = value.trim().parse::<u32>().ok(),
                    _ => {}
                }
            }
        }
        if let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) {
            if width >= 200 && height >= 200 {
                preferences.window_geometry = Some(WindowGeometry {
                    x,
                    y,
                    width,
                    height,
                });
            }
        }
        preferences
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = format!(
            "sound_enabled={}\nsound-volume={}\n",
            self.sound_enabled, self.sound_volume
        );
        if let Some(geometry) = self.window_geometry {
            out.push_str(&format!(
                "window_x={}\nwindow_y={}\nwindow_width={}\nwindow_height={}\n",
                geometry.x, geometry.y, geometry.width, geometry.height
            ));
        }
        fs::write(path, out)
    }

    pub fn sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    pub fn set_sound_enabled(&mut self, enabled: bool) {
        self.sound_enabled = enabled;
    }

    pub fn sound_volume(&self) -> u8 {
        self.sound_volume
    }

    pub fn set_sound_volume(&mut self, volume: u8) {
        self.sound_volume = volume.min(100);
    }

    pub fn window_geometry(&self) -> Option<WindowGeometry> {
        self.window_geometry
    }

    pub fn set_window_geometry(&mut self, geometry: Option<WindowGeometry>) {
        self.window_geometry = geometry;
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
        assert_eq!(Preferences::default().sound_volume(), DEFAULT_SOUND_VOLUME);
        assert_eq!(Preferences::default().window_geometry(), None);
    }

    #[test]
    fn round_trips_sound_preference_and_window_geometry() {
        let path = temp_path("prefs");
        let mut preferences = Preferences::default();
        preferences.set_sound_enabled(false);
        preferences.set_sound_volume(45);
        let geometry = WindowGeometry {
            x: -420,
            y: 180,
            width: 1280,
            height: 820,
        };
        preferences.set_window_geometry(Some(geometry));
        preferences.save(&path).expect("save preferences");

        let loaded = Preferences::load(&path);
        assert!(!loaded.sound_enabled());
        assert_eq!(loaded.sound_volume(), 45);
        assert_eq!(loaded.window_geometry(), Some(geometry));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn ignores_malformed_preferences_and_incomplete_geometry() {
        let path = temp_path("prefs-bad");
        fs::write(
            &path,
            "sound_enabled=maybe\nsound-volume=9999x\nwindow_x=10\nwindow_y=20\nwindow_width=oops\nwindow_height=400\n",
        )
        .expect("write preferences");
        let loaded = Preferences::load(&path);
        assert!(loaded.sound_enabled());
        assert_eq!(loaded.sound_volume(), DEFAULT_SOUND_VOLUME);
        assert_eq!(loaded.window_geometry(), None);
        let _ = fs::remove_file(path);
    }
}
