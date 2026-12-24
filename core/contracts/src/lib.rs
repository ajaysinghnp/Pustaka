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

/// Destination of a link annotation or external bookmark. Internal targets
/// stay inside the document; external URIs are opened by the platform shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// Jump directly to a zero-based page in the same document.
    Page(PageIndex),
    /// Open an external URI (for example `https://…` or `mailto:…`).
    Uri(String),
}

/// A clickable link annotation on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    /// Clickable area in display-normalized page coordinates (top-left origin,
    /// after the page's intrinsic rotation, before shell-side extra rotation).
    pub rect: NormalizedRect,
    pub target: LinkTarget,
}

/// A table-of-contents entry.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    /// Internal page target for jump entries.
    pub page_index: Option<PageIndex>,
    /// External URI for entries whose bookmark action opens a link.
    pub url: Option<String>,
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

/// A half-open range of character indices on one page (`end` is exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextRange {
    pub start: usize,
    pub end: usize,
}

impl TextRange {
    /// Build a range from two character indices, ordering them automatically.
    pub fn new(start: usize, end: usize) -> Self {
        if start <= end {
            Self { start, end }
        } else {
            Self {
                start: end,
                end: start,
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Clamp the range to a page with `char_count` characters.
    pub fn clamped(&self, char_count: usize) -> Self {
        Self {
            start: self.start.min(char_count),
            end: self.end.min(char_count),
        }
    }
}

/// One extractable character and its display-normalized bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageTextChar {
    pub ch: char,
    /// Bounding box in display-normalized coordinates after the page's
    /// intrinsic rotation has been applied (before shell-side extra rotation).
    /// A zero-area rect marks a control character such as a line break.
    pub rect: NormalizedRect,
}

/// Extractable text for one page, in reading order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageText {
    pub chars: Vec<PageTextChar>,
}

impl PageText {
    pub fn char_count(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Plain text for the whole page.
    pub fn text(&self) -> String {
        self.selection_text(TextRange {
            start: 0,
            end: self.chars.len(),
        })
    }

    /// Plain text for a character range, normalizing PDF line endings.
    pub fn selection_text(&self, range: TextRange) -> String {
        let range = range.clamped(self.chars.len());
        let raw: String = self.chars[range.start..range.end]
            .iter()
            .map(|item| item.ch)
            .collect();
        raw.replace("\r\n", "\n").replace('\r', "\n")
    }

    /// Highlight rectangles for a character range, merged into line-like
    /// boxes so selection overlays read as continuous bands.
    pub fn selection_rects(&self, range: TextRange) -> Vec<NormalizedRect> {
        let range = range.clamped(self.chars.len());
        let mut rects: Vec<NormalizedRect> = Vec::new();
        for item in &self.chars[range.start..range.end] {
            let next = item.rect;
            if next.width <= 0.0 || next.height <= 0.0 {
                continue;
            }
            if let Some(last) = rects.last_mut() {
                if boxes_share_line(*last, next) {
                    let x0 = last.x.min(next.x);
                    let y0 = last.y.min(next.y);
                    let x1 = (last.x + last.width).max(next.x + next.width);
                    let y1 = (last.y + last.height).max(next.y + next.height);
                    *last = NormalizedRect {
                        x: x0,
                        y: y0,
                        width: x1 - x0,
                        height: y1 - y0,
                    };
                    continue;
                }
            }
            rects.push(next);
        }
        rects
    }

    /// Find the caret boundary (character insertion index) nearest to a
    /// display-normalized point in intrinsic-rotated page space.
    pub fn caret_index_at(&self, x: f32, y: f32) -> usize {
        let mut best: Option<(usize, f32, bool)> = None;
        for (index, item) in self.chars.iter().enumerate() {
            let rect = item.rect;
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }
            let nearest_x = x.clamp(rect.x, rect.x + rect.width);
            let nearest_y = y.clamp(rect.y, rect.y + rect.height);
            let dx = nearest_x - x;
            let dy = nearest_y - y;
            let distance = dx * dx + dy * dy;
            let after = if rect.height > rect.width * 1.8 {
                y > rect.y + rect.height * 0.5
            } else {
                x > rect.x + rect.width * 0.5
            };
            if best.is_none_or(|(_, best_distance, _)| distance < best_distance) {
                best = Some((index, distance, after));
            }
        }
        match best {
            Some((index, _, after)) => {
                if after {
                    (index + 1).min(self.chars.len())
                } else {
                    index
                }
            }
            None => 0,
        }
    }
}

fn boxes_share_line(a: NormalizedRect, b: NormalizedRect) -> bool {
    let a_x1 = a.x + a.width;
    let a_y1 = a.y + a.height;
    let b_x1 = b.x + b.width;
    let b_y1 = b.y + b.height;

    let vertical_overlap = a_y1.min(b_y1) - a.y.max(b.y);
    let horizontal_overlap = a_x1.min(b_x1) - a.x.max(b.x);
    let horizontal_gap = (a.x.max(b.x) - a_x1.min(b_x1)).max(0.0);
    let vertical_gap = (a.y.max(b.y) - a_y1.min(b_y1)).max(0.0);

    let tall_a = a.height > a.width * 1.5;
    let tall_b = b.height > b.width * 1.5;
    let same_horizontal_line = vertical_overlap > 0.5 * a.height.min(b.height)
        && horizontal_gap <= a.height.max(b.height) * 1.1;
    let same_vertical_line = tall_a
        && tall_b
        && horizontal_overlap > 0.5 * a.width.min(b.width)
        && vertical_gap <= a.width.max(b.width) * 1.1;
    same_horizontal_line || same_vertical_line
}

/// Supported highlight colors for text annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HighlightColor {
    #[default]
    Yellow,
    Green,
    Pink,
}

impl HighlightColor {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Pink => "pink",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "yellow" => Some(Self::Yellow),
            "green" => Some(Self::Green),
            "pink" => Some(Self::Pink),
            _ => None,
        }
    }
}

/// A persisted highlight annotation on a page's extracted text range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextHighlight {
    pub page_index: PageIndex,
    pub range: TextRange,
    pub color: HighlightColor,
}

/// Stable per-document identifier for a comment annotation.
pub type CommentId = u64;

/// A point in display-normalized `[0, 1]` page coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NormalizedPoint {
    pub x: f32,
    pub y: f32,
}

impl NormalizedPoint {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        }
    }

    /// Rotate this point clockwise by a multiple of 90 degrees within the
    /// displayed page box.
    pub fn rotated_clockwise(self, degrees: u16) -> Self {
        match degrees % 360 {
            90 => Self {
                x: 1.0 - self.y,
                y: self.x,
            },
            180 => Self {
                x: 1.0 - self.x,
                y: 1.0 - self.y,
            },
            270 => Self {
                x: self.y,
                y: 1.0 - self.x,
            },
            _ => self,
        }
    }
}

/// Ink color shared by freehand strokes and free text annotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InkColor {
    #[default]
    Ink,
    Red,
    Blue,
    Green,
}

impl InkColor {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Ink => "ink",
            Self::Red => "red",
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key.trim() {
            "ink" | "black" => Some(Self::Ink),
            "red" => Some(Self::Red),
            "blue" => Some(Self::Blue),
            "green" => Some(Self::Green),
            _ => None,
        }
    }
}

/// A persisted freehand stroke drawn over a PDF page.
///
/// Points use display-normalized intrinsic page coordinates (before
/// shell-side extra rotation), so strokes stay anchored when the page is
/// rotated or zoomed. `width` is a fraction of the displayed page width.
#[derive(Debug, Clone, PartialEq)]
pub struct PageStroke {
    pub page_index: PageIndex,
    pub color: InkColor,
    pub width: f32,
    pub points: Vec<NormalizedPoint>,
}

/// Stable per-document identifier for a free text annotation.
pub type TextAnnotationId = u64;

/// A persisted free text box placed over a PDF page. `(x, y)` is the top-left
/// anchor in intrinsic display-normalized page coordinates; `size` is the font
/// height as a fraction of the page height.
#[derive(Debug, Clone, PartialEq)]
pub struct PageTextAnnotation {
    pub id: TextAnnotationId,
    pub page_index: PageIndex,
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: InkColor,
    pub size: f32,
}

/// A user comment attached to a location on a page. The anchor coordinates are
/// display-normalized `[0, 1]` top-left page coordinates in the page's
/// intrinsic orientation (before shell-side extra rotation), so comments stay
/// anchored when the page is rotated or zoomed.
#[derive(Debug, Clone, PartialEq)]
pub struct PageComment {
    pub id: CommentId,
    pub page_index: PageIndex,
    pub x: f32,
    pub y: f32,
    pub text: String,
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
    /// True when the document's first and last PDF pages act as the physical
    /// front/back covers instead of synthetic metadata covers.
    pub cover_pages_from_pdf: bool,
    /// PDF page rendered as the front cover when `cover_pages_from_pdf` is on.
    pub front_cover_page: Option<PageIndex>,
    /// PDF page rendered as the back cover when `cover_pages_from_pdf` is on.
    pub back_cover_page: Option<PageIndex>,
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
    /// Treat the document's first and last PDF pages as the physical front and
    /// back covers, leaving the remaining pages as interior content.
    SetPdfCoverPages(bool),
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
    TextExtractionFailed(String),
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
            Self::TextExtractionFailed(msg) => write!(f, "text extraction failed: {msg}"),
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
    /// Return clickable link annotations for one page, with display-normalized
    /// rectangles and their in-document or external targets.
    fn page_links(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<Vec<PageLink>, PustakaError>;
    fn search(
        &self,
        handle: DocumentHandle,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError>;
    /// Extract page text with per-character normalized geometry for text
    /// selection/copy and annotation overlays.
    fn page_text(
        &self,
        handle: DocumentHandle,
        page_index: PageIndex,
    ) -> Result<PageText, PustakaError>;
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

    fn test_page_text() -> PageText {
        let mut chars = Vec::new();
        for (index, ch) in "Hello\r\nWorld".chars().enumerate() {
            let rect = match index {
                0 => NormalizedRect {
                    x: 0.10,
                    y: 0.10,
                    width: 0.05,
                    height: 0.05,
                },
                1 => NormalizedRect {
                    x: 0.15,
                    y: 0.10,
                    width: 0.05,
                    height: 0.05,
                },
                2 => NormalizedRect {
                    x: 0.20,
                    y: 0.10,
                    width: 0.05,
                    height: 0.05,
                },
                3 => NormalizedRect {
                    x: 0.25,
                    y: 0.10,
                    width: 0.05,
                    height: 0.05,
                },
                4 => NormalizedRect {
                    x: 0.30,
                    y: 0.10,
                    width: 0.05,
                    height: 0.05,
                },
                5 | 6 => NormalizedRect::default(),
                7 => NormalizedRect {
                    x: 0.10,
                    y: 0.20,
                    width: 0.05,
                    height: 0.05,
                },
                8 => NormalizedRect {
                    x: 0.15,
                    y: 0.20,
                    width: 0.05,
                    height: 0.05,
                },
                9 => NormalizedRect {
                    x: 0.20,
                    y: 0.20,
                    width: 0.05,
                    height: 0.05,
                },
                _ => NormalizedRect::default(),
            };
            chars.push(PageTextChar { ch, rect });
        }
        PageText { chars }
    }

    #[test]
    fn page_text_selection_text_normalizes_line_endings() {
        let text = test_page_text();
        assert_eq!(text.text(), "Hello\nWorld");
        let range = TextRange::new(8, 2);
        assert_eq!(range, TextRange { start: 2, end: 8 });
        assert_eq!(text.selection_text(range), "llo\nW");
        assert_eq!(text.selection_text(TextRange::new(90, 99)), "");
    }

    #[test]
    fn page_text_selection_rects_merge_lines_not_separate_lines() {
        let text = test_page_text();
        let rects = text.selection_rects(TextRange::new(0, 10));
        assert_eq!(rects.len(), 2, "expected one box per line, got {rects:?}");
        assert!((rects[0].x - 0.10).abs() < 1e-6);
        assert!((rects[0].width - 0.25).abs() < 1e-6);
        assert!((rects[1].y - 0.20).abs() < 1e-6);
        assert!((rects[1].width - 0.15).abs() < 1e-6);
    }

    #[test]
    fn page_text_caret_index_uses_character_center() {
        let text = test_page_text();
        // Within the first "H" box, left half inserts before it, right half after.
        assert_eq!(text.caret_index_at(0.11, 0.12), 0);
        assert_eq!(text.caret_index_at(0.14, 0.12), 1);
        assert_eq!(text.caret_index_at(0.23, 0.22), 10);
    }

    #[test]
    fn normalized_point_rotates_clockwise_around_page_box() {
        let point = NormalizedPoint { x: 0.2, y: 0.3 };
        assert_eq!(point.rotated_clockwise(0), point);
        let r90 = point.rotated_clockwise(90);
        assert!((r90.x - 0.7).abs() < 1e-6 && (r90.y - 0.2).abs() < 1e-6);
        let r180 = point.rotated_clockwise(180);
        assert!((r180.x - 0.8).abs() < 1e-6 && (r180.y - 0.7).abs() < 1e-6);
        let r270 = point.rotated_clockwise(270);
        assert!((r270.x - 0.3).abs() < 1e-6 && (r270.y - 0.8).abs() < 1e-6);
        assert_eq!(point.rotated_clockwise(360), point);
    }

    #[test]
    fn ink_color_keys_round_trip() {
        for color in [
            InkColor::Ink,
            InkColor::Red,
            InkColor::Blue,
            InkColor::Green,
        ] {
            assert_eq!(InkColor::from_key(color.as_key()), Some(color));
        }
        assert_eq!(InkColor::from_key("black"), Some(InkColor::Ink));
        assert_eq!(InkColor::from_key("purple"), None);
    }
}
