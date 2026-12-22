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
}
