//! OS-appropriate application data locations.

use std::path::{Path, PathBuf};

/// Resolved application directories for the current OS.
#[derive(Debug, Clone)]
pub struct AppPaths {
    data_dir: PathBuf,
}

impl AppPaths {
    /// Resolve the default app data directory without external dependencies.
    pub fn default_for_app() -> Self {
        Self {
            data_dir: default_data_dir(),
        }
    }

    /// Override the data directory (useful for tests).
    pub fn with_data_dir(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn recent_files_path(&self) -> PathBuf {
        self.data_dir.join("recent-files.txt")
    }

    pub fn preferences_path(&self) -> PathBuf {
        self.data_dir.join("preferences.txt")
    }

    pub fn reading_positions_path(&self) -> PathBuf {
        self.data_dir.join("reading-positions.txt")
    }

    pub fn highlights_path(&self) -> PathBuf {
        self.data_dir.join("highlights.txt")
    }

    pub fn comments_path(&self) -> PathBuf {
        self.data_dir.join("comments.txt")
    }

    pub fn bookmarks_path(&self) -> PathBuf {
        self.data_dir.join("bookmarks.txt")
    }

    pub fn strokes_path(&self) -> PathBuf {
        self.data_dir.join("strokes.txt")
    }

    pub fn text_notes_path(&self) -> PathBuf {
        self.data_dir.join("text-annotations.txt")
    }

    /// Best-effort directory creation.
    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)
    }
}

fn default_data_dir() -> PathBuf {
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Pustaka");
        }
    }

    if cfg!(target_os = "windows") {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Pustaka");
        }
    }

    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("pustaka");
    }

    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("pustaka");
    }

    PathBuf::from(".pustaka")
}
