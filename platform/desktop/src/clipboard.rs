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

/// Write a page bitmap to the system clipboard as an image.
pub trait ImageClipboard {
    /// Write tightly packed RGBA8 pixels (`width * height * 4` bytes).
    fn set_image_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String>;
}

impl ImageClipboard for SystemClipboard {
    fn set_image_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
        let expected = width as usize * height as usize * 4;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err("image dimensions do not match pixel buffer".to_string());
        }
        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        clipboard
            .set_image(arboard::ImageData {
                width: width as usize,
                height: height as usize,
                bytes: std::borrow::Cow::Borrowed(rgba),
            })
            .map_err(|error| error.to_string())
    }
}
