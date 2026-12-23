//! Native file dialogs behind a trait so tests/shells can substitute fakes.

use std::path::PathBuf;

/// Minimal file-picking interface used by the desktop shell.
pub trait FileDialog {
    /// Ask the user for a PDF file. Returns `None` when cancelled.
    fn pick_pdf(&self) -> Option<PathBuf>;

    /// Ask the user for a folder. Returns `None` when cancelled.
    fn pick_folder(&self) -> Option<PathBuf> {
        None
    }

    /// Ask the user where to save a PNG page image. Returns `None` when cancelled.
    fn save_png(&self, default_name: &str) -> Option<PathBuf> {
        let _ = default_name;
        None
    }
}

/// Native dialog implementation backed by `rfd`.
#[derive(Debug, Default, Clone, Copy)]
pub struct RfdFileDialog;

impl FileDialog for RfdFileDialog {
    fn pick_folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Open Folder")
            .pick_folder()
    }

    fn pick_pdf(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .set_title("Open PDF")
            .pick_file()
    }

    fn save_png(&self, default_name: &str) -> Option<PathBuf> {
        let path = rfd::FileDialog::new()
            .add_filter("PNG image", &["png"])
            .set_title("Export Page as PNG")
            .set_file_name(default_name)
            .save_file()?;
        if path
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("png"))
        {
            Some(path.with_extension("png"))
        } else {
            Some(path)
        }
    }
}
