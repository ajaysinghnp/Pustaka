//! Stable logical contract shared by every Pustaka target.
//!
//! The contract is deliberately platform-agnostic: it contains no UI toolkit
//! types, no OS dialog types, and no filesystem policy. Desktop, mobile, and
//! web shells integrate through this surface (directly or via FFI/WASM
//! bindings), so behavior does not drift between targets.
//!
//! Page indices are **zero-based** throughout this contract.

use std::path::PathBuf;

/// Opaque handle to an open document owned by a [`DocumentEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentHandle(pub u64);

/// Opaque handle to a reader session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionHandle(pub u64);

/// Zero-based page index.
pub type PageIndex = u32;

/// Default width (logical px) at or above which auto spread mode is used.
pub const DEFAULT_SPREAD_BREAKPOINT_PX: f32 = 906.0;

/// A4 portrait aspect ratio (width / height).
pub const A4_ASPECT: f32 = 210.0 / 297.0;

/// Where a document comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum DocumentSource {
    /// A local filesystem path.
    Path(PathBuf),
    /// An in-memory document (already fetched/read by the caller).
    Bytes {
        /// Optional display name for the document.
        name: Option<String>,
        /// Raw PDF bytes.
        data: Vec<u8>,
    },
}

/// Document-level metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DocumentInfo {
    pub page_count: u32,
    pub title: Option<String>,
    pub author: Option<String>,
    pub outline_available: bool,
}

/// Per-page geometry in PDF points (1/72 inch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageInfo {
    pub width_pt: f32,
    pub height_pt: f32,
    /// Page rotation in degrees (0, 90, 180, 270).
    pub rotation: u16,
}

impl PageInfo {
    /// Width / height after applying the intrinsic page rotation.
    pub fn aspect_ratio(&self) -> f32 {
        self.aspect_ratio_with_extra_rotation(0)
    }

    /// Width / height after applying the intrinsic rotation plus a
    /// caller-requested clockwise rotation in degrees.
    pub fn aspect_ratio_with_extra_rotation(&self, extra_rotation: u16) -> f32 {
        let total_rotation = (self.rotation as u32 + extra_rotation as u32) % 360;
        let (w, h) = match total_rotation {
            90 | 270 => (self.height_pt, self.width_pt),
            _ => (self.width_pt, self.height_pt),
        };
        if h <= 0.0 {
            A4_ASPECT
        } else {
            w / h
        }
    }
}

impl Default for PageInfo {
    fn default() -> Self {
        Self {
            width_pt: 595.0,
            height_pt: 842.0,
            rotation: 0,
        }
    }
}

/// A table-of-contents entry.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub page_index: Option<PageIndex>,
    pub children: Vec<OutlineItem>,
}

/// Search behavior flags shared by every target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchOptions {
    /// Match the exact letter case of the query.
    pub match_case: bool,
    /// Only match complete words (bounded by punctuation or whitespace).
    pub match_whole_word: bool,
}

/// A rectangle normalized to a page's displayed area.
///
/// Coordinates are relative to the page's top-left display corner after the
/// page's intrinsic rotation has been applied, with values in the `0.0..=1.0`
/// range. This lets shells place highlights on top of a scaled page image
/// without dealing with PDF points or rotation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl NormalizedRect {
    /// Rotate this rectangle clockwise by a multiple of 90 degrees within the
    /// displayed page box, returning coordinates in the same normalized space
    /// for the rotated page.
    pub fn rotated_clockwise(self, degrees: u16) -> Self {
        match degrees % 360 {
            90 => Self {
                x: 1.0 - self.y - self.height,
                y: self.x,
                width: self.height,
                height: self.width,
            },
            180 => Self {
                x: 1.0 - self.x - self.width,
                y: 1.0 - self.y - self.height,
                width: self.width,
                height: self.height,
            },
            270 => Self {
                x: self.y,
                y: 1.0 - self.x - self.width,
                width: self.height,
                height: self.width,
            },
            _ => self,
        }
    }
}

/// One matching occurrence of a search query in a document.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchMatch {
    pub page_index: PageIndex,
    /// Short readable excerpt around the match for result lists.
    pub snippet: String,
    /// Highlight rectangles in display-normalized page coordinates, ordered
    /// from the first to the last line segment of the match.
    pub rects: Vec<NormalizedRect>,
}

/// How pages are displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    /// Spread when the viewport is wide enough, single page otherwise.
    #[default]
    SpreadAuto,
    /// Always one page.
    Single,
    /// Always two pages side by side.
    SpreadDouble,
}

/// Zoom state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoomMode {
    FitWidth,
    FitPage,
    ActualSize,
    Percent(f32),
}

impl Default for ZoomMode {
    fn default() -> Self {
        Self::FitPage
    }
}

/// Viewport size in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width_px: f32,
    pub height_px: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            width_px: 1180.0,
            height_px: 764.0,
        }
    }
}

/// Observable reader state.
#[derive(Debug, Clone, PartialEq)]
pub struct ReaderState {
    pub current_page: PageIndex,
    pub page_count: u32,
    pub view_mode: ViewMode,
    /// Whether the current layout shows two pages.
    pub spread: bool,
    /// True when the book is closed on its synthetic front cover. No PDF page
    /// is visible in this state; `visible_pages` is empty.
    pub at_front_cover: bool,
    /// True when the book is closed on its synthetic back cover. No PDF page
    /// is visible in this state; `visible_pages` is empty.
    pub at_back_cover: bool,
    /// Pages currently visible, in reading order. Empty while resting on a
    /// synthetic front/back cover.
    pub visible_pages: Vec<PageIndex>,
    /// Extra clockwise rotation in degrees (0, 90, 180, 270) for each entry of
    /// `visible_pages`, aligned by index. Empty while `visible_pages` is empty.
    pub visible_page_rotations: Vec<u16>,
    pub zoom: ZoomMode,
    /// Document-level view rotation (separate from per-page rotation).
    pub rotation: u16,
    pub can_next: bool,
    pub can_prev: bool,
}

/// Commands accepted by a reader session.
#[derive(Debug, Clone, PartialEq)]
pub enum ReaderAction {
    NextPage,
    PrevPage,
    GoToPage(PageIndex),
    SetViewMode(ViewMode),
    SetZoom(ZoomMode),
    SetRotation(u16),
    /// Rotate one page clockwise or counter-clockwise by 90 degrees. This is
    /// stored per page and does not affect other pages.
    RotatePage {
        page_index: PageIndex,
        clockwise: bool,
    },
    SetViewport(Viewport),
}

/// A request to rasterize one page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderRequest {
    pub page_index: PageIndex,
    pub target_width: u32,
    pub target_height: u32,
    pub rotation: u16,
    pub dpr: f32,
}

impl RenderRequest {
    pub fn new(page_index: PageIndex, target_width: u32, target_height: u32) -> Self {
        Self {
            page_index,
            target_width: target_width.max(1),
            target_height: target_height.max(1),
            rotation: 0,
            dpr: 1.0,
        }
    }
}

/// A rasterized page.
///
/// `pixels` is RGBA8, row-major, top-left origin, tightly packed
/// (`width * height * 4` bytes).
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPage {
    pub page_index: PageIndex,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub pixels: Vec<u8>,
}

impl RenderedPage {
    pub fn expected_len(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// Errors surfaced by the core to every target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PustakaError {
    EngineUnavailable(String),
    InvalidSource(String),
    DocumentOpen(String),
    DocumentNotFound(DocumentHandle),
    PasswordRequired,
    PageOutOfRange {
        page_index: PageIndex,
        page_count: u32,
    },
    RenderFailed(String),
    SearchFailed(String),
    OutlineUnavailable,
    Unsupported(String),
    Io(String),
    NotImplemented(&'static str),
}

impl std::fmt::Display for PustakaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EngineUnavailable(msg) => write!(f, "engine unavailable: {msg}"),
            Self::InvalidSource(msg) => write!(f, "invalid source: {msg}"),
            Self::DocumentOpen(msg) => write!(f, "could not open document: {msg}"),
            Self::DocumentNotFound(handle) => write!(f, "document handle {} not found", handle.0),
            Self::PasswordRequired => write!(f, "document is password protected"),
            Self::PageOutOfRange {
                page_index,
                page_count,
            } => write!(
                f,
                "page index {page_index} is out of range (page count {page_count})"
            ),
            Self::RenderFailed(msg) => write!(f, "render failed: {msg}"),
            Self::SearchFailed(msg) => write!(f, "search failed: {msg}"),
            Self::OutlineUnavailable => write!(f, "document has no outline"),
            Self::Unsupported(msg) => write!(f, "unsupported: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::NotImplemented(what) => write!(f, "not implemented: {what}"),
        }
    }
}

impl std::error::Error for PustakaError {}

/// Core events. Shells may translate these into their own event systems.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    DocumentLoaded { info: DocumentInfo },
    StateChanged { state: ReaderState },
    PageRendered { page_index: PageIndex },
    RenderProgress { done: u32, total: u32 },
    Error { message: String },
}

/// The document engine surface every target consumes.
pub trait DocumentEngine {
    fn open(&mut self, source: &DocumentSource) -> Result<DocumentHandle, PustakaError>;
    fn close(&mut self, handle: DocumentHandle) -> Result<(), PustakaError>;
    fn document_info(&self, handle: DocumentHandle) -> Result<DocumentInfo, PustakaError>;
    fn page_info(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<PageInfo, PustakaError>;
    fn outline(&self, handle: DocumentHandle) -> Result<Vec<OutlineItem>, PustakaError>;
    fn search(
        &self,
        handle: DocumentHandle,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError>;
    fn render_page(
        &mut self,
        handle: DocumentHandle,
        request: &RenderRequest,
    ) -> Result<RenderedPage, PustakaError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_page_aspect_swaps_dimensions() {
        let page = PageInfo {
            width_pt: 595.0,
            height_pt: 842.0,
            rotation: 90,
        };
        let aspect = page.aspect_ratio();
        assert!((aspect - 842.0 / 595.0).abs() < 1e-5);
    }

    #[test]
    fn render_request_clamps_dimensions() {
        let req = RenderRequest::new(0, 0, 0);
        assert_eq!(req.target_width, 1);
        assert_eq!(req.target_height, 1);
    }

    #[test]
    fn extra_rotation_swaps_aspect_ratio() {
        let page = PageInfo {
            width_pt: 595.0,
            height_pt: 842.0,
            rotation: 0,
        };
        let rotated = page.aspect_ratio_with_extra_rotation(90);
        assert!((rotated - 842.0 / 595.0).abs() < 1e-5);
        let both = PageInfo {
            rotation: 90,
            ..page
        };
        assert!((both.aspect_ratio_with_extra_rotation(90) - 595.0 / 842.0).abs() < 1e-5);
    }

    #[test]
    fn normalized_rect_rotates_clockwise() {
        let rect = NormalizedRect {
            x: 0.1,
            y: 0.2,
            width: 0.3,
            height: 0.4,
        };
        let right = rect.rotated_clockwise(90);
        assert!((right.x - 0.4).abs() < 1e-6);
        assert!((right.y - 0.1).abs() < 1e-6);
        assert!((right.width - 0.4).abs() < 1e-6);
        assert!((right.height - 0.3).abs() < 1e-6);

        let back = rect.rotated_clockwise(180);
        assert!((back.x - 0.6).abs() < 1e-6);
        assert!((back.y - 0.4).abs() < 1e-6);

        let left = rect.rotated_clockwise(270);
        assert!((left.x - 0.2).abs() < 1e-6);
        assert!((left.y - 0.6).abs() < 1e-6);
        assert_eq!(rect.rotated_clockwise(360), rect);
    }
}
