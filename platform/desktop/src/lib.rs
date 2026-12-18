//! Desktop platform adapters.
//!
//! These modules own OS concerns (native dialogs, app data locations, recent
//! files) behind small interfaces consumed by the desktop app shell.

pub mod dialogs;
pub mod paths;
pub mod recent;

pub use dialogs::{FileDialog, RfdFileDialog};
pub use paths::AppPaths;
pub use recent::RecentFiles;
