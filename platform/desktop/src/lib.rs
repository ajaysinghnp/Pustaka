//! Desktop platform adapters.
//!
//! These modules own OS concerns (native dialogs, app data locations, recent
//! files, preference persistence, sound playback) behind small interfaces
//! consumed by the desktop app shell.

pub mod audio;
pub mod dialogs;
pub mod paths;
pub mod recent;
pub mod settings;

pub use audio::PageTurnSound;
pub use dialogs::{FileDialog, RfdFileDialog};
pub use paths::AppPaths;
pub use recent::RecentFiles;
pub use settings::Preferences;
