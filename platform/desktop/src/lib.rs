//! Desktop platform adapters.
//!
//! These modules own OS concerns (native dialogs, app data locations, recent
//! files, preference/position/highlight persistence, clipboard access, sound
//! playback) behind small interfaces consumed by the desktop app shell.

pub mod audio;
pub mod bookmarks;
pub mod clipboard;
pub mod comments;
pub mod dialogs;
pub mod highlights;
pub mod image_export;
pub mod paths;
pub mod print;
pub mod reading_positions;
pub mod recent;
pub mod settings;
pub mod strokes;
pub mod text_notes;
pub mod urls;

pub use audio::PageTurnSound;
pub use bookmarks::BookmarkStore;
pub use clipboard::{ImageClipboard, SystemClipboard, TextClipboard};
pub use comments::CommentStore;
pub use dialogs::{FileDialog, RfdFileDialog};
pub use highlights::HighlightStore;
pub use image_export::{encode_png, write_png_file};
pub use paths::AppPaths;
pub use print::{print_pdf_file, print_pdf_file_with_options, PrintOptions};
pub use reading_positions::{ReadingPosition, ReadingPositions};
pub use recent::RecentFiles;
pub use settings::{Preferences, WindowGeometry};
pub use strokes::StrokeStore;
pub use text_notes::TextNoteStore;
pub use urls::{normalize_external_url, open_external_url};
