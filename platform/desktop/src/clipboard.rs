//! OS clipboard adapter behind a tiny interface for the desktop shell.

/// Write plain text to the system clipboard.
pub trait TextClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    fn get_text(&mut self) -> Result<String, String>;
}

/// Native clipboard implementation backed by `arboard` (already used by
/// Slint's winit backend on desktop targets).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClipboard;

impl TextClipboard for SystemClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        clipboard.get_text().map_err(|error| error.to_string())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        clipboard
            .set_text(text.to_owned())
            .map_err(|error| error.to_string())
    }
}
