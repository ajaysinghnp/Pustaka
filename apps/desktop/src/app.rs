//! Desktop shell wiring: engine + session + Slint UI.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use pustaka_contract::{
    DocumentEngine, DocumentHandle, DocumentSource, HighlightColor, InkColor, LinkTarget,
    NormalizedPoint, NormalizedRect, OutlineItem, PageComment, PageIndex, PageInfo, PageLink,
    PageStroke, PageText, PageTextAnnotation, PustakaError, ReaderAction, ReaderState,
    RenderRequest, RenderedPage, SearchMatch, SearchOptions, TextHighlight, TextRange, Viewport,
    A4_ASPECT,
};
use pustaka_engine::{PdfiumBackend, PustakaEngine, ReaderSession};
use pustaka_platform_desktop::{
    open_external_url, print_pdf_file_with_options, write_png_file, AppPaths, BookmarkStore,
    CommentStore, FileDialog, HighlightStore, ImageClipboard, PageTurnSound, Preferences,
    PrintOptions, ReadingPosition, ReadingPositions, RecentFiles, RfdFileDialog, StrokeStore,
    SystemClipboard, TextClipboard, TextNoteStore, WindowGeometry,
};
use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::{
    Color, ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

use crate::{
    CommentItem, CommentPin, HighlightRect, LinkItem, MainWindow, OverlayRect, PageEntry,
    RecentDocument, SavedHighlightRect, SearchResult, StrokeItem, TextNoteItem, TocEntry, ToolItem,
};

/// Long edge (in pixels) used when rasterizing a page for the reader stage.
const PAGE_RENDER_LONG_EDGE: f32 = 1400.0;

/// Fallback paper tone used when a PDF cover's edge color is unavailable.
const DEFAULT_COVER_TINT: Color = Color::from_rgb_u8(0xf7, 0xf4, 0xee);
const PAGE_CACHE_MAX_PAGES: usize = 24;
const PAGE_CACHE_MAX_BYTES: usize = 160 * 1024 * 1024;
const FLIP_DURATION: Duration = Duration::from_millis(420);
const FLIP_FAST_DURATION: Duration = Duration::from_millis(210);
const MIN_ZOOM: f32 = 0.5;
const MAX_ZOOM: f32 = 3.0;

/// Built-in fixture so the reader always has something to show on first launch.
const DEMO_PDF: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../shared/fixtures/demo.pdf"
));

/// Tool template catalog for the welcome page. Flipbook Reader is live; the
/// remaining entries open placeholder pages with planned capabilities.
struct ToolTemplate {
    title: &'static str,
    /// Stroke path (24x24 viewbox) shown on the welcome tool tile.
    icon: &'static str,
    description: &'static str,
    category: &'static str,
    ready: bool,
    features: &'static [&'static str],
}

const TOOL_CATALOG: &[ToolTemplate] = &[
    ToolTemplate {
        title: "Flipbook Reader",
        icon: "M4 4 L10 4 L12 6 L14 4 L20 4 L20 20 L14 20 L12 18 L10 20 L4 20 Z M12 6 L12 18",
        description: "Open a PDF with realistic page turns.",
        category: "Read",
        ready: true,
        features: &[
            "Hardcover flipbook navigation and spread view",
            "Text search, selection, copy, and highlights",
            "Per-page rotation, zoom, and fullscreen reading",
        ],
    },
    ToolTemplate {
        title: "Merge PDF",
        icon: "M4 4 L4 10 L12 14 L20 10 L20 4 M12 14 L12 20",
        description: "Combine multiple PDFs into one file.",
        category: "Organize",
        ready: false,
        features: &[
            "Add two or more PDF files in a chosen order",
            "Reorder, remove, or include page ranges",
            "Save a combined PDF without changing sources",
        ],
    },
    ToolTemplate {
        title: "Split PDF",
        icon: "M5 5 L10 5 L10 19 L5 19 Z M14 5 L19 5 L19 19 L14 19 Z M12 3 L12 21",
        description: "Extract pages into separate files.",
        category: "Organize",
        ready: false,
        features: &[
            "Split by page ranges or fixed intervals",
            "Extract only selected pages",
            "Preserve bookmarks and page quality",
        ],
    },
    ToolTemplate {
        title: "Compress PDF",
        icon: "M4 9 L9 9 L9 4 M15 4 L15 9 L20 9 M20 15 L15 15 L15 20 M9 20 L9 15 L4 15",
        description: "Reduce file size for sharing.",
        category: "Optimize",
        ready: false,
        features: &[
            "Choose quality presets with size estimates",
            "Downsample embedded images",
            "Keep selectable text and vector content",
        ],
    },
    ToolTemplate {
        title: "OCR / Scan",
        icon: "M4 8 L4 4 L8 4 M16 4 L20 4 L20 8 M20 16 L20 20 L16 20 M8 20 L4 20 L4 16 M8 10 L16 10 M8 14 L13 14",
        description: "Recognize text in scanned pages. (MCP-ready later)",
        category: "Intelligence",
        ready: false,
        features: &[
            "Make image-only scans searchable",
            "Add an invisible text layer",
            "Reuse OCR through the future built-in MCP bridge",
        ],
    },
    ToolTemplate {
        title: "Organize Pages",
        icon: "M4 4 L12 4 L12 12 L4 12 Z M14 4 L20 4 L20 12 L14 12 Z M4 14 L12 14 L12 20 L4 20 Z M14 14 L20 14 L20 20 L14 20 Z",
        description: "Reorder, delete, extract, and rotate pages.",
        category: "Organize",
        ready: false,
        features: &[
            "Thumbnail grid with drag-to-reorder",
            "Delete, duplicate, and extract pages",
            "Bulk rotate and insert blank pages",
        ],
    },
    ToolTemplate {
        title: "Convert PDF",
        icon: "M20 12 A8 8 0 1 1 12 4 M20 4 L20 9 L15 9 M4 12 A8 8 0 0 1 12 20 M4 20 L4 15 L9 15",
        description: "Export pages to images or editable formats.",
        category: "Export",
        ready: false,
        features: &[
            "Export PNG/JPEG page images",
            "Export text or document formats",
            "Choose page ranges and resolution",
        ],
    },
    ToolTemplate {
        title: "Import PDF",
        icon: "M12 3 L12 14 M7 10 L12 15 L17 10 M4 16 L4 20 L20 20 L20 16",
        description: "Insert pages from another PDF into this document.",
        category: "Organize",
        ready: false,
        features: &[
            "Choose a source PDF and page ranges",
            "Insert at the start, end, or after any page",
            "Keep imported pages' quality and layout",
        ],
    },
    ToolTemplate {
        title: "Export PDF",
        icon: "M12 15 L12 4 M7 9 L12 4 L17 9 M4 16 L4 20 L20 20 L20 16",
        description: "Save pages as images, text, or a new PDF.",
        category: "Export",
        ready: false,
        features: &[
            "Export all pages or a selected range",
            "Choose image quality and resolution presets",
            "Keep or flatten annotations in the output",
        ],
    },
    ToolTemplate {
        title: "Extract Text",
        icon: "M7 4 L17 4 L17 20 L7 20 Z M10 9 L14 9 M10 13 L14 13 M10 17 L13 17",
        description: "Save or copy selectable text from pages.",
        category: "Export",
        ready: false,
        features: &[
            "Plain-text extraction across all pages",
            "Optional layout preservation",
            "Per-page preview before saving",
        ],
    },
    ToolTemplate {
        title: "Print",
        icon: "M7 8 L7 4 L17 4 L17 8 M5 8 L19 8 L19 16 L17 16 L17 20 L7 20 L7 16 L5 16 Z",
        description: "Print pages or spreads with preview.",
        category: "Export",
        ready: false,
        features: &[
            "Print all pages, ranges, or current spread",
            "Booklet/spread layout options",
            "Native print dialog integration",
        ],
    },
    ToolTemplate {
        title: "Protect / Unlock",
        icon: "M8 11 L8 8 A4 4 0 0 1 16 8 L16 11 M6 11 L18 11 L18 20 L6 20 Z M12 14 L12 17",
        description: "Add or remove passwords and permissions.",
        category: "Security",
        ready: false,
        features: &[
            "Password-protect new copies",
            "Unlock PDFs you are authorized to edit",
            "Control printing and copying permissions",
        ],
    },
    ToolTemplate {
        title: "Sign & Fill",
        icon: "M3 19 Q7 9 10 15 Q13 20 15 12 Q16 8 19 10 M14 20 L21 20",
        description: "Add signatures, initials, and form values.",
        category: "Edit",
        ready: false,
        features: &[
            "Draw, type, or place a signature",
            "Fill common form fields",
            "Save reusable signature presets",
        ],
    },
    ToolTemplate {
        title: "Redact",
        icon: "M4 7 L20 7 L20 13 L4 13 Z M4 17 L14 17",
        description: "Permanently remove sensitive content.",
        category: "Security",
        ready: false,
        features: &[
            "Mark text, regions, and pages for removal",
            "Flatten redactions before export",
            "Verify hidden metadata is stripped",
        ],
    },
    ToolTemplate {
        title: "Add Watermark",
        icon: "M12 3 C12 3 6 10 6 14 A6 6 0 0 0 18 14 C18 10 12 3 12 3 Z",
        description: "Stamp text or images across pages.",
        category: "Edit",
        ready: false,
        features: &[
            "Text and image watermarks",
            "Opacity, rotation, and placement controls",
            "Apply to selected pages or every page",
        ],
    },
    ToolTemplate {
        title: "Page Numbers",
        icon: "M10 4 L14 4 L13 20 L9 20 Z M5 9 L19 9 M5 15 L19 15",
        description: "Insert automatic numbering and headers.",
        category: "Edit",
        ready: false,
        features: &[
            "Numbering styles and starting value",
            "Headers, footers, and margins",
            "Apply to selected page ranges",
        ],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TextTool {
    #[default]
    Read,
    Select,
    Highlight,
    Comment,
    Draw,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SelectionDrag {
    page_index: PageIndex,
    side: usize,
    anchor: usize,
    focus: usize,
    moved: bool,
    /// Highlight under the initial click in Highlight mode; removed when the
    /// gesture ends without selecting text.
    candidate_removal: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TextSelection {
    page_index: PageIndex,
    range: TextRange,
}

/// Empty margins around a page's text/content bounding box in display-
/// normalized coordinates. Flip triggers are confined to these margins.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ContentMargins {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Default for ContentMargins {
    fn default() -> Self {
        Self {
            left: 1.0,
            right: 1.0,
            top: 1.0,
            bottom: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CommentEditorTarget {
    New {
        page_index: PageIndex,
        x: f32,
        y: f32,
    },
    Edit {
        index: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TextEditorTarget {
    New {
        page_index: PageIndex,
        x: f32,
        y: f32,
    },
    Edit {
        index: usize,
    },
}

#[derive(Clone, Debug)]
struct AnnotationSnapshot {
    strokes: Vec<PageStroke>,
    text_notes: Vec<PageTextAnnotation>,
    highlights: Vec<TextHighlight>,
    next_text_note_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ContextMenuState {
    side: usize,
    page_index: PageIndex,
    /// Anchor in intrinsic display-normalized page space (unrotated).
    anchor_x: f32,
    anchor_y: f32,
    highlight: Option<usize>,
    comment: Option<usize>,
    text_note: Option<usize>,
    bookmarked: bool,
    menu_x: f32,
    menu_y: f32,
}

#[derive(Debug, Clone)]
struct TocEntryData {
    depth: i32,
    title: String,
    page_index: Option<PageIndex>,
    url: Option<String>,
}

pub struct AppState {
    engine: PustakaEngine<PdfiumBackend>,
    handle: Option<DocumentHandle>,
    session: Option<ReaderSession>,
    cache: PageCache,
    dialog: RfdFileDialog,
    paths: AppPaths,
    recent: RecentFiles,
    preferences: Preferences,
    reading_positions: ReadingPositions,
    highlight_store: HighlightStore,
    comment_store: CommentStore,
    bookmark_store: BookmarkStore,
    stroke_store: StrokeStore,
    text_note_store: TextNoteStore,
    bookmarks: Vec<PageIndex>,
    strokes: Vec<PageStroke>,
    text_notes: Vec<PageTextAnnotation>,
    next_text_note_id: u64,
    selected_text_note: Option<usize>,
    text_note_drag: Option<usize>,
    undo_stack: Vec<AnnotationSnapshot>,
    redo_stack: Vec<AnnotationSnapshot>,
    drawing: Option<PageStroke>,
    ink_color: InkColor,
    ink_width_index: i32,
    text_editor: Option<TextEditorTarget>,
    text_editor_can_delete: bool,
    presentation_mode: bool,
    presentation_annotations: bool,
    presentation_prev_fullscreen: bool,
    workspace_dir: Option<PathBuf>,
    workspace_files: Vec<PathBuf>,
    /// Net queued page-flip steps requested while a flip animation runs.
    /// Drained one step per completed flip so rapid navigation (held arrow
    /// keys, repeated edge clicks) chains flips without dead time or lost
    /// input. Clamped to a small range.
    pending_flip_steps: i32,
    document_key: Option<PathBuf>,
    clipboard: SystemClipboard,
    sound: PageTurnSound,
    flip: Option<FlipState>,
    title: String,
    author: String,
    status: String,
    last_viewport: Viewport,
    last_fullscreen: bool,
    welcome_targets: Vec<WelcomeTarget>,
    search: SearchState,
    page_texts: HashMap<PageIndex, PageText>,
    highlights: Vec<TextHighlight>,
    comments: Vec<PageComment>,
    next_comment_id: u64,
    comment_editor: Option<CommentEditorTarget>,
    comments_open: bool,
    /// Digital table of contents / page-list drawer state.
    toc_open: bool,
    toc_tab: i32,
    toc_entries: Vec<TocEntryData>,
    page_links: HashMap<PageIndex, Vec<PageLink>>,
    context_menu: Option<ContextMenuState>,
    tool_mode: TextTool,
    highlight_color: HighlightColor,
    selection: Option<TextSelection>,
    selection_drag: Option<SelectionDrag>,
    active_tool: Option<usize>,
    /// True while the Select tool was armed automatically by hovering the page.
    auto_tool: bool,
    /// Whether the pointer is currently over the page block (including its
    /// hit surfaces). The floating selection bar lies outside this block, so
    /// an active selection keeps the auto-armed tool alive while the pointer
    /// travels to the bar.
    page_hovered: bool,
    /// Page shown in the in-app print preview dialog.
    print_preview_page: PageIndex,
}

#[derive(Default)]
struct SearchState {
    open: bool,
    query: String,
    options: SearchOptions,
    matches: Vec<SearchMatch>,
    active: Option<usize>,
    /// Whether the active match has been explicitly focused yet. After a
    /// fresh query the first result is highlighted but the page is not turned
    /// until the user presses Next/Enter or clicks a result.
    active_visited: bool,
    error: Option<String>,
}

#[derive(Clone)]
enum WelcomeTarget {
    Demo,
    Path(PathBuf),
}

struct FlipState {
    target: FlipTarget,
    forward: bool,
    started: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlipTarget {
    FrontCover,
    Page(PageIndex),
    BackCover,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlipKind {
    Normal,
    OpenCover,
    CloseCover,
    OpenBack,
    CloseBack,
}

struct ViewImages {
    left: Image,
    right: Option<Image>,
}

struct CachedPage {
    image: Image,
    bytes: usize,
}

type PageCacheKey = (PageIndex, u16);

#[derive(Default)]
struct PageCache {
    entries: HashMap<PageCacheKey, CachedPage>,
    order: VecDeque<PageCacheKey>,
    bytes: usize,
}

impl PageCache {
    fn get(&self, page_index: PageIndex, rotation: u16) -> Option<Image> {
        self.entries
            .get(&(page_index, rotation))
            .map(|entry| entry.image.clone())
    }

    fn insert(&mut self, page_index: PageIndex, rotation: u16, image: Image, bytes: usize) {
        let key = (page_index, rotation);
        if self.entries.contains_key(&key) {
            return;
        }
        self.entries.insert(key, CachedPage { image, bytes });
        self.order.push_back(key);
        self.bytes = self.bytes.saturating_add(bytes);
        self.evict();
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
    }

    fn evict(&mut self) {
        while self.order.len() > PAGE_CACHE_MAX_PAGES || self.bytes > PAGE_CACHE_MAX_BYTES {
            // Always keep at least the most recently inserted page.
            if self.order.len() <= 1 {
                break;
            }
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(entry.bytes);
            }
        }
    }
}

impl AppState {
    pub fn new() -> Self {
        let engine = PustakaEngine::new(PdfiumBackend::new());
        let paths = AppPaths::default_for_app();
        let recent = RecentFiles::load(&paths.recent_files_path());
        let preferences = Preferences::load(&paths.preferences_path());
        let reading_positions = ReadingPositions::load(&paths.reading_positions_path());
        let highlight_store = HighlightStore::load(&paths.highlights_path());
        let comment_store = CommentStore::load(&paths.comments_path());
        let bookmark_store = BookmarkStore::load(&paths.bookmarks_path());
        let stroke_store = StrokeStore::load(&paths.strokes_path());
        let text_note_store = TextNoteStore::load(&paths.text_notes_path());
        let workspace_dir = preferences
            .workspace_dir()
            .map(PathBuf::from)
            .filter(|dir| dir.is_dir());
        let workspace_files = workspace_dir
            .as_deref()
            .map(list_workspace_pdfs)
            .unwrap_or_default();
        let sound = PageTurnSound::new();
        sound.set_volume(f32::from(preferences.sound_volume()) / 100.0);

        Self {
            engine,
            handle: None,
            session: None,
            cache: PageCache::default(),
            dialog: RfdFileDialog,
            paths,
            recent,
            preferences,
            reading_positions,
            highlight_store,
            comment_store,
            bookmark_store,
            stroke_store,
            text_note_store,
            bookmarks: Vec::new(),
            strokes: Vec::new(),
            text_notes: Vec::new(),
            next_text_note_id: 1,
            selected_text_note: None,
            text_note_drag: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            drawing: None,
            ink_color: InkColor::Ink,
            ink_width_index: 1,
            text_editor: None,
            text_editor_can_delete: false,
            presentation_mode: false,
            presentation_annotations: true,
            presentation_prev_fullscreen: false,
            workspace_dir,
            workspace_files,
            pending_flip_steps: 0,
            document_key: None,
            clipboard: SystemClipboard,
            sound,
            flip: None,
            title: "Pustaka".to_string(),
            author: String::new(),
            status: "Open a PDF or choose a recent document to start reading.".to_string(),
            last_viewport: default_viewport(),
            last_fullscreen: false,
            welcome_targets: Vec::new(),
            search: SearchState::default(),
            page_texts: HashMap::new(),
            highlights: Vec::new(),
            comments: Vec::new(),
            next_comment_id: 1,
            comment_editor: None,
            comments_open: false,
            toc_open: false,
            toc_tab: 0,
            toc_entries: Vec::new(),
            page_links: HashMap::new(),
            context_menu: None,
            tool_mode: TextTool::Read,
            highlight_color: HighlightColor::Yellow,
            selection: None,
            selection_drag: None,
            active_tool: None,
            auto_tool: false,
            page_hovered: false,
            print_preview_page: 0,
        }
    }

    /// Load and cache the extractable text and character geometry for a page.
    fn ensure_page_text(&mut self, page_index: PageIndex) -> Option<&PageText> {
        if !self.page_texts.contains_key(&page_index) {
            let text = match self.handle {
                Some(handle) => self
                    .engine
                    .page_text(handle, page_index)
                    .unwrap_or_default(),
                None => PageText::default(),
            };
            self.page_texts.insert(page_index, text);
        }
        self.page_texts.get(&page_index)
    }

    /// Load and cache clickable link annotations for a page.
    fn ensure_page_links(&mut self, page_index: PageIndex) -> &[PageLink] {
        if !self.page_links.contains_key(&page_index) {
            let links = match self.handle {
                Some(handle) => self
                    .engine
                    .page_links(handle, page_index)
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            self.page_links.insert(page_index, links);
        }
        self.page_links
            .get(&page_index)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Extra clockwise rotation for one page, from the active session.
    fn page_rotation(&self, page_index: PageIndex) -> u16 {
        self.session
            .as_ref()
            .map(|session| session.page_rotation(page_index))
            .unwrap_or(0)
    }

    /// Render a page image, reusing the per-document cache when possible.
    fn page_image(&mut self, page_index: PageIndex, rotation: u16) -> Result<Image, PustakaError> {
        let rotation = rotation % 360;
        if let Some(image) = self.cache.get(page_index, rotation) {
            return Ok(image);
        }

        let handle = self
            .handle
            .ok_or(PustakaError::DocumentNotFound(DocumentHandle(0)))?;
        let page_info = self.engine.page_info(handle, page_index)?;
        let (width, height) = render_dimensions(&page_info, rotation);
        let request = RenderRequest {
            rotation,
            ..RenderRequest::new(page_index, width, height)
        };
        let rendered = self.engine.render_page(handle, &request)?;
        let bytes = rendered.pixels.len();
        let image = to_image(&rendered);
        self.cache
            .insert(page_index, rotation, image.clone(), bytes);
        Ok(image)
    }

    /// Render a page to a raw RGBA8 bitmap for image copy / export.
    fn render_page_rgba(
        &mut self,
        page_index: PageIndex,
        rotation: u16,
    ) -> Result<(u32, u32, Vec<u8>), PustakaError> {
        let rotation = rotation % 360;
        let handle = self
            .handle
            .ok_or(PustakaError::DocumentNotFound(DocumentHandle(0)))?;
        let page_info = self.engine.page_info(handle, page_index)?;
        let (width, height) = render_dimensions(&page_info, rotation);
        let request = RenderRequest {
            rotation,
            ..RenderRequest::new(page_index, width, height)
        };
        let rendered = self.engine.render_page(handle, &request)?;
        Ok((rendered.width, rendered.height, rendered.pixels))
    }

    fn render_visible_pages(
        &mut self,
        visible: &[PageIndex],
        rotations: &[u16],
    ) -> Result<ViewImages, PustakaError> {
        let Some((&first, rest)) = visible.split_first() else {
            return Err(PustakaError::PageOutOfRange {
                page_index: 0,
                page_count: 0,
            });
        };
        let first_rotation = rotations.first().copied().unwrap_or(0);
        let left = self.page_image(first, first_rotation)?;
        let right = match rest.first() {
            Some(&second) => {
                let second_rotation = rotations.get(1).copied().unwrap_or(0);
                Some(self.page_image(second, second_rotation)?)
            }
            None => None,
        };
        Ok(ViewImages { left, right })
    }

    /// Render the pages exposed by a state; synthetic covers expose none.
    fn render_state_pages(&mut self, state: &ReaderState) -> Result<ViewImages, PustakaError> {
        if state.visible_pages.is_empty() {
            return Ok(ViewImages {
                left: Image::default(),
                right: None,
            });
        }
        self.render_visible_pages(&state.visible_pages, &state.visible_page_rotations)
    }

    /// Render the page that would be revealed by turning forward/backward.
    /// Returns the image plus whether the adjacent state is a synthetic cover.
    fn peek_target(&mut self, forward: bool) -> (Image, bool) {
        let Some(session) = self.session.as_ref().cloned() else {
            return (Image::default(), false);
        };
        let state = session.state();
        if (forward && !state.can_next) || (!forward && !state.can_prev) {
            return (Image::default(), false);
        }
        let mut target = session;
        let action = if forward {
            ReaderAction::NextPage
        } else {
            ReaderAction::PrevPage
        };
        let target_state = target.dispatch(action);
        if target_state.at_front_cover || target_state.at_back_cover {
            if target_state.cover_pages_from_pdf {
                let page = if target_state.at_front_cover {
                    target_state.front_cover_page.unwrap_or(0)
                } else {
                    target_state
                        .back_cover_page
                        .unwrap_or_else(|| target_state.page_count.saturating_sub(1))
                };
                return (self.page_image(page, 0).unwrap_or_default(), false);
            }
            return (Image::default(), true);
        }
        match self.render_state_pages(&target_state) {
            Ok(images) => {
                if forward {
                    (images.right.unwrap_or(images.left), false)
                } else {
                    (images.left, false)
                }
            }
            Err(_) => (Image::default(), false),
        }
    }
}

fn search_summary(search: &SearchState) -> String {
    if let Some(error) = &search.error {
        return format!("Search failed: {error}");
    }
    let query = search.query.trim();
    if query.is_empty() {
        return "Type to search this document.".to_string();
    }
    if search.matches.is_empty() {
        return "No matches".to_string();
    }
    match search.active {
        Some(index) => format!("{} of {} matches", index + 1, search.matches.len()),
        None => format!("{} matches", search.matches.len()),
    }
}

fn run_search(ui: &MainWindow, state: &mut AppState) {
    state.search.error = None;
    let query = state.search.query.trim().to_string();
    if query.is_empty() {
        state.search.matches.clear();
        state.search.active = None;
        state.search.active_visited = false;
        return;
    }
    let Some(handle) = state.handle else {
        state.search.matches.clear();
        state.search.active = None;
        state.search.active_visited = false;
        return;
    };

    let options = state.search.options;
    match state.engine.search(handle, &query, &options) {
        Ok(matches) => {
            state.search.matches = matches;
            state.search.active = if state.search.matches.is_empty() {
                None
            } else {
                Some(0)
            };
            state.search.active_visited = false;
        }
        Err(error) => {
            state.search.matches.clear();
            state.search.active = None;
            state.search.active_visited = false;
            state.search.error = Some(error.to_string());
            state.status = format!("Search failed: {error}");
            ui.set_status_text(state.status.clone().into());
        }
    }
}

fn highlights_for_page(
    state: &AppState,
    page: Option<PageIndex>,
    rotation: u16,
) -> Vec<HighlightRect> {
    let Some(page) = page else {
        return Vec::new();
    };
    if !state.search.open {
        return Vec::new();
    }
    let mut highlights = Vec::new();
    for (index, found) in state.search.matches.iter().enumerate() {
        if found.page_index != page {
            continue;
        }
        let active = state.search.active == Some(index);
        for rect in &found.rects {
            let rotated = rect.rotated_clockwise(rotation);
            highlights.push(HighlightRect {
                x: rotated.x,
                y: rotated.y,
                w: rotated.width,
                h: rotated.height,
                active,
            });
        }
    }
    highlights
}

fn push_highlights(ui: &MainWindow, state: &AppState) {
    let (visible, rotations) = state
        .session
        .as_ref()
        .map(|session| {
            let state = session.state();
            (state.visible_pages, state.visible_page_rotations)
        })
        .unwrap_or_default();
    let left = highlights_for_page(
        state,
        visible.first().copied(),
        rotations.first().copied().unwrap_or(0),
    );
    let right = highlights_for_page(
        state,
        visible.get(1).copied(),
        rotations.get(1).copied().unwrap_or(0),
    );
    ui.set_left_highlights(ModelRc::new(VecModel::from(left)));
    ui.set_right_highlights(ModelRc::new(VecModel::from(right)));
}

fn highlight_kind(color: HighlightColor) -> i32 {
    match color {
        HighlightColor::Yellow => 0,
        HighlightColor::Green => 1,
        HighlightColor::Pink => 2,
    }
}

fn highlight_color_from_kind(kind: i32) -> HighlightColor {
    match kind {
        1 => HighlightColor::Green,
        2 => HighlightColor::Pink,
        _ => HighlightColor::Yellow,
    }
}

/// Convert a display-normalized point on a page that has extra clockwise
/// rotation back into the unrotated page space used by `PageText`.
fn unrotate_point(rotation: u16, x: f32, y: f32) -> (f32, f32) {
    match rotation % 360 {
        90 => (y, 1.0 - x),
        180 => (1.0 - x, 1.0 - y),
        270 => (1.0 - y, x),
        _ => (x, y),
    }
}

/// Convert an unrotated page-space point to display-normalized coordinates
/// after applying extra clockwise rotation — the inverse of `unrotate_point`.
fn rotate_point(rotation: u16, x: f32, y: f32) -> (f32, f32) {
    match rotation % 360 {
        90 => (1.0 - y, x),
        180 => (1.0 - x, 1.0 - y),
        270 => (y, 1.0 - x),
        _ => (x, y),
    }
}

fn visible_page_for_side(state: &AppState, side: usize) -> Option<(PageIndex, u16)> {
    let session = state.session.as_ref()?;
    let reader = session.state();
    if reader.at_front_cover || reader.at_back_cover {
        return None;
    }
    let page = if side == 1 {
        *reader.visible_pages.get(1)?
    } else {
        *reader.visible_pages.first()?
    };
    let rotation = if side == 1 {
        reader.visible_page_rotations.get(1).copied().unwrap_or(0)
    } else {
        reader.visible_page_rotations.first().copied().unwrap_or(0)
    };
    Some((page, rotation))
}

fn saved_highlights_for_page(
    state: &AppState,
    page: Option<PageIndex>,
    rotation: u16,
) -> Vec<SavedHighlightRect> {
    let Some(page) = page else {
        return Vec::new();
    };
    let Some(text) = state.page_texts.get(&page) else {
        return Vec::new();
    };
    let mut rects = Vec::new();
    for highlight in state
        .highlights
        .iter()
        .filter(|highlight| highlight.page_index == page)
    {
        for rect in text.selection_rects(highlight.range) {
            let rotated = rect.rotated_clockwise(rotation);
            rects.push(SavedHighlightRect {
                x: rotated.x,
                y: rotated.y,
                w: rotated.width,
                h: rotated.height,
                kind: highlight_kind(highlight.color),
            });
        }
    }
    rects
}

/// Empty margins around the page's text/content bounds after the shell's
/// clockwise page rotation. Returns `None` when the page has no text boxes,
/// leaving the full hover/flip trigger reach available.
fn page_content_margins(
    state: &AppState,
    page: PageIndex,
    rotation: u16,
) -> Option<ContentMargins> {
    let text = state.page_texts.get(&page)?;
    content_margins_for_text(text, rotation)
}

fn content_margins_for_text(text: &PageText, rotation: u16) -> Option<ContentMargins> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for item in &text.chars {
        let rect = item.rect;
        if rect.width <= 0.0
            || rect.height <= 0.0
            || !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
        {
            continue;
        }
        min_x = min_x.min(rect.x);
        min_y = min_y.min(rect.y);
        max_x = max_x.max(rect.x + rect.width);
        max_y = max_y.max(rect.y + rect.height);
    }
    if !min_x.is_finite() || !min_y.is_finite() {
        return None;
    }
    let bounds = NormalizedRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
    .rotated_clockwise(rotation);
    Some(ContentMargins {
        left: bounds.x.clamp(0.0, 1.0),
        right: (1.0 - bounds.x - bounds.width).clamp(0.0, 1.0),
        top: bounds.y.clamp(0.0, 1.0),
        bottom: (1.0 - bounds.y - bounds.height).clamp(0.0, 1.0),
    })
}

fn selection_for_page(
    state: &AppState,
    page: Option<PageIndex>,
    rotation: u16,
) -> Vec<OverlayRect> {
    let Some(page) = page else {
        return Vec::new();
    };
    let Some(selection) = state.selection else {
        return Vec::new();
    };
    if selection.page_index != page || selection.range.is_empty() {
        return Vec::new();
    }
    let Some(text) = state.page_texts.get(&page) else {
        return Vec::new();
    };
    text.selection_rects(selection.range)
        .into_iter()
        .map(|rect| {
            let rotated = rect.rotated_clockwise(rotation);
            OverlayRect {
                x: rotated.x,
                y: rotated.y,
                w: rotated.width,
                h: rotated.height,
            }
        })
        .collect()
}

fn comments_for_page(state: &AppState, page: Option<PageIndex>, rotation: u16) -> Vec<CommentPin> {
    let Some(page) = page else {
        return Vec::new();
    };
    state
        .comments
        .iter()
        .enumerate()
        .filter(|(_, comment)| comment.page_index == page)
        .map(|(index, comment)| {
            let (x, y) = rotate_point(rotation, comment.x, comment.y);
            CommentPin {
                index: i32::try_from(index).unwrap_or(i32::MAX),
                x,
                y,
                label: format!("{}", index + 1).into(),
                preview: comment_preview(&comment.text).into(),
            }
        })
        .collect()
}

fn comment_items(state: &AppState) -> Vec<CommentItem> {
    state
        .comments
        .iter()
        .map(|comment| CommentItem {
            page: format!("Page {}", comment.page_index + 1).into(),
            text: comment.text.clone().into(),
            detail: format!("at {:.0}%, {:.0}%", comment.x * 100.0, comment.y * 100.0).into(),
        })
        .collect()
}

fn push_comments(ui: &MainWindow, state: &AppState) {
    let (visible, rotations) = match state.session.as_ref() {
        Some(session) => {
            let reader = session.state();
            if reader.at_front_cover || reader.at_back_cover {
                (Vec::new(), Vec::new())
            } else {
                (reader.visible_pages, reader.visible_page_rotations)
            }
        }
        None => (Vec::new(), Vec::new()),
    };
    let left = visible.first().copied();
    let right = visible.get(1).copied();
    let left_rotation = rotations.first().copied().unwrap_or(0);
    let right_rotation = rotations.get(1).copied().unwrap_or(0);
    ui.set_left_comments(ModelRc::new(VecModel::from(comments_for_page(
        state,
        left,
        left_rotation,
    ))));
    ui.set_right_comments(ModelRc::new(VecModel::from(comments_for_page(
        state,
        right,
        right_rotation,
    ))));
    ui.set_comment_items(ModelRc::new(VecModel::from(comment_items(state))));
    ui.set_comments_open(state.comments_open);
}

fn flatten_outline(items: &[OutlineItem], depth: i32, out: &mut Vec<TocEntryData>) {
    for item in items {
        let title = item.title.trim();
        let title = if title.is_empty() {
            "Untitled".to_string()
        } else {
            title.to_string()
        };
        out.push(TocEntryData {
            depth,
            title,
            page_index: item.page_index,
            url: item.url.clone(),
        });
        flatten_outline(&item.children, depth + 1, out);
    }
}

fn push_toc_ui(ui: &MainWindow, state: &AppState) {
    let toc_items: Vec<TocEntry> = state
        .toc_entries
        .iter()
        .map(|entry| {
            let external = entry.page_index.is_none() && entry.url.is_some();
            let page_label = entry
                .page_index
                .map(|page| format!("{}", page + 1))
                .unwrap_or_default();
            TocEntry {
                title: entry.title.clone().into(),
                depth: entry.depth,
                page_label: page_label.into(),
                external,
            }
        })
        .collect();

    let (page_count, visible_pages) = state
        .session
        .as_ref()
        .map(|session| {
            let reader = session.state();
            let visible = if reader.at_front_cover || reader.at_back_cover {
                Vec::new()
            } else {
                reader.visible_pages
            };
            (reader.page_count, visible)
        })
        .unwrap_or((0, Vec::new()));
    let page_items: Vec<PageEntry> = (0..page_count)
        .map(|page| PageEntry {
            label: format!("Page {}", page + 1).into(),
            number: i32::try_from(page).unwrap_or(i32::MAX),
            active: visible_pages.contains(&page),
        })
        .collect();

    ui.set_toc_open(state.toc_open);
    ui.set_toc_tab(state.toc_tab);
    ui.set_toc_has_outline(!state.toc_entries.is_empty());
    ui.set_toc_items(ModelRc::new(VecModel::from(toc_items)));
    ui.set_page_items(ModelRc::new(VecModel::from(page_items)));
}

fn link_items_for_side(state: &mut AppState, side: usize) -> Vec<LinkItem> {
    let Some((page, rotation)) = visible_page_for_side(state, side) else {
        return Vec::new();
    };
    let links = state.ensure_page_links(page).to_vec();
    links
        .into_iter()
        .map(|link| {
            let rect = link.rect.rotated_clockwise(rotation);
            let tip = match &link.target {
                LinkTarget::Page(page) => format!("Go to page {}", page + 1),
                LinkTarget::Uri(uri) => format!("Open link: {uri}"),
            };
            LinkItem {
                x: rect.x,
                y: rect.y,
                w: rect.width,
                h: rect.height,
                tip: tip.into(),
            }
        })
        .collect()
}

fn push_page_links(ui: &MainWindow, state: &mut AppState) {
    let left = link_items_for_side(state, 0);
    let right = link_items_for_side(state, 1);
    ui.set_left_links(ModelRc::new(VecModel::from(left)));
    ui.set_right_links(ModelRc::new(VecModel::from(right)));
}

fn clear_toc_ui(ui: &MainWindow, state: &mut AppState) {
    state.toc_open = false;
    state.toc_tab = 0;
    state.toc_entries.clear();
    state.page_links.clear();
    ui.set_toc_open(false);
    ui.set_toc_tab(0);
    ui.set_toc_has_outline(false);
    ui.set_toc_items(ModelRc::new(VecModel::from(Vec::<TocEntry>::new())));
    ui.set_page_items(ModelRc::new(VecModel::from(Vec::<PageEntry>::new())));
    ui.set_left_links(ModelRc::new(VecModel::from(Vec::<LinkItem>::new())));
    ui.set_right_links(ModelRc::new(VecModel::from(Vec::<LinkItem>::new())));
}

fn goto_page_index(ui: &MainWindow, state: &mut AppState, page_index: PageIndex) {
    close_context_menu(ui, state);
    state.flip = None;
    state.pending_flip_steps = 0;
    state.selection = None;
    state.selection_drag = None;
    let Some(session) = state.session.as_mut() else {
        return;
    };
    session.dispatch(ReaderAction::GoToPage(page_index));
    state.status = format!("Jumped to page {}.", page_index + 1);
    sync_auto_tool(ui, state);
    refresh(ui, state);
}

fn activate_link_target(ui: &MainWindow, state: &mut AppState, target: LinkTarget) {
    match target {
        LinkTarget::Page(page_index) => {
            goto_page_index(ui, state, page_index);
        }
        LinkTarget::Uri(uri) => match open_external_url(&uri) {
            Ok(url) => {
                state.status = format!("Opened link in browser: {url}");
            }
            Err(error) => {
                state.status = format!("Could not open link: {error}");
            }
        },
    }
    ui.set_status_text(state.status.clone().into());
}

fn toggle_toc_drawer(ui: &MainWindow, state: &mut AppState) {
    if state.session.is_none() {
        return;
    }
    if state.toc_open {
        state.toc_open = false;
        push_toc_ui(ui, state);
        return;
    }
    if state.search.open {
        close_search(ui, state);
    }
    if state.comments_open {
        state.comments_open = false;
        ui.set_comments_open(false);
    }
    close_context_menu(ui, state);
    state.toc_open = true;
    state.toc_tab = if state.toc_entries.is_empty() { 1 } else { 0 };
    push_toc_ui(ui, state);
}

fn close_toc_drawer(ui: &MainWindow, state: &mut AppState) {
    if !state.toc_open {
        return;
    }
    state.toc_open = false;
    ui.set_toc_open(false);
}

fn set_toc_tab(ui: &MainWindow, state: &mut AppState, tab: i32) {
    state.toc_tab = if tab == 1 { 1 } else { 0 };
    ui.set_toc_tab(state.toc_tab);
}

fn toc_entry_clicked(ui: &MainWindow, state: &mut AppState, index: usize) {
    let Some(entry) = state.toc_entries.get(index).cloned() else {
        return;
    };
    if let Some(page_index) = entry.page_index {
        goto_page_index(ui, state, page_index);
    } else if let Some(url) = entry.url {
        activate_link_target(ui, state, LinkTarget::Uri(url));
    } else {
        state.status = "This contents entry has no destination.".to_string();
        ui.set_status_text(state.status.clone().into());
    }
}

fn page_entry_clicked(ui: &MainWindow, state: &mut AppState, page_index: usize) {
    let Some(page_index) = PageIndex::try_from(page_index).ok() else {
        return;
    };
    goto_page_index(ui, state, page_index);
}

fn link_clicked(ui: &MainWindow, state: &mut AppState, side: usize, index: usize) {
    let Some((page, _)) = visible_page_for_side(state, side) else {
        return;
    };
    let target = state
        .ensure_page_links(page)
        .get(index)
        .map(|link| link.target.clone());
    if let Some(target) = target {
        activate_link_target(ui, state, target);
    }
}

fn ink_kind(color: InkColor) -> i32 {
    match color {
        InkColor::Ink => 0,
        InkColor::Red => 1,
        InkColor::Blue => 2,
        InkColor::Green => 3,
    }
}

fn ink_color_from_kind(kind: i32) -> InkColor {
    match kind {
        1 => InkColor::Red,
        2 => InkColor::Blue,
        3 => InkColor::Green,
        _ => InkColor::Ink,
    }
}

fn stroke_width_for_index(index: i32) -> f32 {
    match index {
        0 => 0.0025,
        2 => 0.009,
        _ => 0.005,
    }
}

fn text_size_for_index(index: i32) -> f32 {
    match index {
        0 => 0.022,
        2 => 0.05,
        _ => 0.034,
    }
}

fn stroke_commands(points: &[(f32, f32)]) -> String {
    let mut commands = String::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        if index > 0 {
            commands.push(' ');
        }
        let command = if index == 0 { 'M' } else { 'L' };
        commands.push_str(&format!(
            "{command} {:.2} {:.2}",
            x.clamp(0.0, 1.0) * 1000.0,
            y.clamp(0.0, 1.0) * 1000.0
        ));
    }
    commands
}

fn strokes_for_page(state: &AppState, page: Option<PageIndex>, rotation: u16) -> Vec<StrokeItem> {
    let Some(page) = page else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut push_stroke = |stroke: &PageStroke, draft: bool| {
        if stroke.page_index != page || stroke.points.is_empty() {
            return;
        }
        let mut points: Vec<(f32, f32)> = stroke
            .points
            .iter()
            .map(|point| rotate_point(rotation, point.x, point.y))
            .collect();
        if points.len() == 1 {
            let (x, y) = points[0];
            points.push(((x + 0.002).min(1.0), y));
        }
        items.push(StrokeItem {
            commands: stroke_commands(&points).into(),
            kind: ink_kind(stroke.color),
            width: stroke.width,
            draft,
        });
    };
    for stroke in &state.strokes {
        push_stroke(stroke, false);
    }
    if let Some(draft) = &state.drawing {
        push_stroke(draft, true);
    }
    items
}

fn text_notes_for_page(
    state: &AppState,
    page: Option<PageIndex>,
    rotation: u16,
) -> Vec<TextNoteItem> {
    let Some(page) = page else {
        return Vec::new();
    };
    state
        .text_notes
        .iter()
        .enumerate()
        .filter(|(_, note)| note.page_index == page)
        .map(|(index, note)| {
            let (x, y) = rotate_point(rotation, note.x, note.y);
            TextNoteItem {
                index: i32::try_from(index).unwrap_or(i32::MAX),
                x,
                y,
                text: note.text.clone().into(),
                kind: ink_kind(note.color),
                size: note.size,
            }
        })
        .collect()
}

/// Push persisted highlights, the active selection, comment pins, strokes,
/// text notes, and tool-mode chrome.
fn push_text_overlays(ui: &MainWindow, state: &mut AppState) {
    let (visible, rotations) = match state.session.as_ref() {
        Some(session) => {
            let reader = session.state();
            if reader.at_front_cover || reader.at_back_cover {
                (Vec::new(), Vec::new())
            } else {
                (reader.visible_pages, reader.visible_page_rotations)
            }
        }
        None => (Vec::new(), Vec::new()),
    };

    // Physical bookmark ribbons + toolbar bookmark state.
    let bookmarked =
        |page: Option<PageIndex>| page.is_some_and(|page| state.bookmarks.contains(&page));
    ui.set_left_bookmarked(bookmarked(visible.first().copied()));
    ui.set_right_bookmarked(bookmarked(visible.get(1).copied()));
    let current_page = state
        .session
        .as_ref()
        .map(|session| session.state())
        .filter(|reader| !reader.at_front_cover && !reader.at_back_cover)
        .map(|reader| reader.current_page);
    ui.set_current_bookmarked(bookmarked(current_page));

    // A selection belongs to the visible page and to the Select/Highlight
    // tools; navigating away or switching tools clears it so the floating
    // action bar and Ctrl/Cmd+C never apply to hidden text.
    if let Some(selection) = state.selection {
        if !matches!(state.tool_mode, TextTool::Select | TextTool::Highlight)
            || !visible.contains(&selection.page_index)
        {
            state.selection = None;
            state.selection_drag = None;
        }
    }

    // Load text for every visible page so both selection overlays and the
    // content-aware flip trigger margins know where the page text sits.
    for page in &visible {
        state.ensure_page_text(*page);
    }

    let left = visible.first().copied();
    let right = visible.get(1).copied();
    let left_rotation = rotations.first().copied().unwrap_or(0);
    let right_rotation = rotations.get(1).copied().unwrap_or(0);
    let left_margins = left
        .and_then(|page| page_content_margins(state, page, left_rotation))
        .unwrap_or_default();
    let right_margins = right
        .and_then(|page| page_content_margins(state, page, right_rotation))
        .unwrap_or_else(|| {
            // Single-page view shows the left page across the whole book, so
            // both side triggers must respect that page's content margins.
            let spread = state
                .session
                .as_ref()
                .map(|session| session.state().spread)
                .unwrap_or(false);
            if spread {
                ContentMargins::default()
            } else {
                left_margins
            }
        });

    ui.set_left_saved_highlights(ModelRc::new(VecModel::from(saved_highlights_for_page(
        state,
        left,
        left_rotation,
    ))));
    ui.set_right_saved_highlights(ModelRc::new(VecModel::from(saved_highlights_for_page(
        state,
        right,
        right_rotation,
    ))));
    ui.set_left_selection(ModelRc::new(VecModel::from(selection_for_page(
        state,
        left,
        left_rotation,
    ))));
    ui.set_right_selection(ModelRc::new(VecModel::from(selection_for_page(
        state,
        right,
        right_rotation,
    ))));
    ui.set_left_strokes(ModelRc::new(VecModel::from(strokes_for_page(
        state,
        left,
        left_rotation,
    ))));
    ui.set_right_strokes(ModelRc::new(VecModel::from(strokes_for_page(
        state,
        right,
        right_rotation,
    ))));
    ui.set_left_text_notes(ModelRc::new(VecModel::from(text_notes_for_page(
        state,
        left,
        left_rotation,
    ))));
    ui.set_right_text_notes(ModelRc::new(VecModel::from(text_notes_for_page(
        state,
        right,
        right_rotation,
    ))));
    ui.set_tool_mode(match state.tool_mode {
        TextTool::Read => 0,
        TextTool::Select => 1,
        TextTool::Highlight => 2,
        TextTool::Comment => 3,
        TextTool::Draw => 4,
        TextTool::Text => 5,
    });
    ui.set_prev_edge_margin(left_margins.left);
    ui.set_prev_top_margin(left_margins.top);
    ui.set_prev_bottom_margin(left_margins.bottom);
    ui.set_next_edge_margin(right_margins.right);
    ui.set_next_top_margin(right_margins.top);
    ui.set_next_bottom_margin(right_margins.bottom);
    ui.set_ink_color(ink_kind(state.ink_color));
    ui.set_ink_width(state.ink_width_index);
    ui.set_presentation_mode(state.presentation_mode);
    ui.set_presentation_annotations(state.presentation_annotations);
    ui.set_highlight_color(highlight_kind(state.highlight_color));
    ui.set_has_any_highlights(!state.highlights.is_empty());
    ui.set_has_any_annotations(!state.strokes.is_empty() || !state.text_notes.is_empty());
    ui.set_can_undo(!state.undo_stack.is_empty());
    ui.set_can_redo(!state.redo_stack.is_empty());
    if state
        .selected_text_note
        .is_some_and(|index| index >= state.text_notes.len())
    {
        state.selected_text_note = None;
    }
    ui.set_selected_text_note(
        state
            .selected_text_note
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1),
    );
    ui.set_selection_active(
        state
            .selection
            .map(|selection| !selection.range.is_empty())
            .unwrap_or(false),
    );
    push_comments(ui, state);
    push_page_links(ui, state);
    push_toc_ui(ui, state);
}

fn save_highlights(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    state.highlight_store.replace(&key, &state.highlights);
    let _ = state.paths.ensure();
    if let Err(error) = state.highlight_store.save(&state.paths.highlights_path()) {
        state.status = format!("Could not save highlights: {error}");
    }
}

fn save_comments(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    state.comment_store.replace(&key, &state.comments);
    let _ = state.paths.ensure();
    if let Err(error) = state.comment_store.save(&state.paths.comments_path()) {
        state.status = format!("Could not save comments: {error}");
    }
}

fn save_strokes(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    state.stroke_store.replace(&key, &state.strokes);
    let _ = state.paths.ensure();
    if let Err(error) = state.stroke_store.save(&state.paths.strokes_path()) {
        state.status = format!("Could not save drawings: {error}");
    }
}

fn save_text_notes(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    state.text_note_store.replace(&key, &state.text_notes);
    let _ = state.paths.ensure();
    if let Err(error) = state.text_note_store.save(&state.paths.text_notes_path()) {
        state.status = format!("Could not save text annotations: {error}");
    }
}

fn save_reading_position(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        return;
    };
    let position = if reader.at_front_cover {
        ReadingPosition::front_cover()
    } else if reader.at_back_cover {
        ReadingPosition::back_cover(reader.page_count.saturating_sub(1))
    } else {
        ReadingPosition::on_page(reader.current_page)
    };
    if state.reading_positions.get(&key) == Some(position) {
        return;
    }
    state.reading_positions.set(key, position);
    let _ = state.paths.ensure();
    if let Err(error) = state
        .reading_positions
        .save(&state.paths.reading_positions_path())
    {
        state.status = format!("Could not save reading position: {error}");
    }
}

fn restore_reading_position(session: &mut ReaderSession, position: ReadingPosition) {
    if position.at_front_cover || session.page_count() == 0 {
        return;
    }
    if position.at_back_cover {
        let last = session.page_count().saturating_sub(1);
        session.dispatch(ReaderAction::GoToPage(last));
        session.dispatch(ReaderAction::NextPage);
    } else {
        session.dispatch(ReaderAction::GoToPage(position.page_index));
    }
}

fn push_rotation_ui(ui: &MainWindow, state: &AppState) {
    let mut can_left = false;
    let mut can_right = false;
    let mut left_label = String::from("Page");
    let mut right_label = String::from("Right page");
    let mut left_deg = 0i32;
    let mut right_deg = 0i32;

    if let Some(session) = state.session.as_ref() {
        let reader = session.state();
        if !reader.at_front_cover && !reader.at_back_cover {
            if let Some(&page) = reader.visible_pages.first() {
                can_left = true;
                left_deg = reader.visible_page_rotations.first().copied().unwrap_or(0) as i32;
                left_label = if reader.spread && reader.visible_pages.len() > 1 {
                    format!("Left page {} ({}°)", page + 1, left_deg)
                } else {
                    format!("Page {} ({}°)", page + 1, left_deg)
                };
            }
            if let Some(&page) = reader.visible_pages.get(1) {
                can_right = true;
                right_deg = reader.visible_page_rotations.get(1).copied().unwrap_or(0) as i32;
                right_label = format!("Right page {} ({}°)", page + 1, right_deg);
            }
        }
    }

    ui.set_can_rotate_left(can_left);
    ui.set_can_rotate_right(can_right);
    ui.set_rotate_left_label(left_label.into());
    ui.set_rotate_right_label(right_label.into());
    ui.set_rotate_left_deg(left_deg);
    ui.set_rotate_right_deg(right_deg);
}

fn find_highlight_at(
    state: &AppState,
    page: PageIndex,
    rotation: u16,
    x: f32,
    y: f32,
) -> Option<usize> {
    let text = state.page_texts.get(&page)?;
    state
        .highlights
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, highlight)| {
            if highlight.page_index != page {
                return None;
            }
            let hit = text
                .selection_rects(highlight.range)
                .into_iter()
                .any(|rect| {
                    let rotated = rect.rotated_clockwise(rotation);
                    x >= rotated.x
                        && x <= rotated.x + rotated.width
                        && y >= rotated.y
                        && y <= rotated.y + rotated.height
                });
            hit.then_some(index)
        })
}

fn find_comment_at(
    state: &AppState,
    page: PageIndex,
    rotation: u16,
    x: f32,
    y: f32,
) -> Option<usize> {
    state
        .comments
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, comment)| {
            if comment.page_index != page {
                return None;
            }
            let (cx, cy) = rotate_point(rotation, comment.x, comment.y);
            ((x - cx).abs() <= 0.03 && (y - cy).abs() <= 0.035).then_some(index)
        })
}

fn comment_preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    let mut out = String::new();
    for (index, ch) in line.chars().enumerate() {
        if index >= 48 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn close_context_menu(ui: &MainWindow, state: &mut AppState) {
    state.context_menu = None;
    ui.set_context_menu_open(false);
}

fn push_context_menu(ui: &MainWindow, state: &AppState) {
    let Some(context) = state.context_menu else {
        ui.set_context_menu_open(false);
        return;
    };
    let spread = state
        .session
        .as_ref()
        .map(|session| session.state().spread && session.state().visible_pages.len() > 1)
        .unwrap_or(false);
    let page_label = if context.side == 1 {
        format!("Right page {}", context.page_index + 1)
    } else if spread {
        format!("Left page {}", context.page_index + 1)
    } else {
        format!("Page {}", context.page_index + 1)
    };
    let highlight_color = context
        .highlight
        .and_then(|index| state.highlights.get(index))
        .map(|highlight| highlight_kind(highlight.color))
        .unwrap_or_else(|| highlight_kind(state.highlight_color));
    let (has_comment, comment_preview_text) = context
        .comment
        .and_then(|index| state.comments.get(index))
        .map(|comment| (true, comment_preview(&comment.text)))
        .unwrap_or((false, String::new()));
    let (has_text_note, text_note_preview_text) = context
        .text_note
        .and_then(|index| state.text_notes.get(index))
        .map(|note| (true, comment_preview(&note.text)))
        .unwrap_or((false, String::new()));

    ui.set_context_menu_open(true);
    ui.set_context_menu_x(context.menu_x);
    ui.set_context_menu_y(context.menu_y);
    ui.set_context_page_label(page_label.into());
    ui.set_context_can_rotate(true);
    ui.set_context_has_highlight(context.highlight.is_some());
    ui.set_context_highlight_color(highlight_color);
    ui.set_context_bookmarked(context.bookmarked);
    ui.set_context_has_comment(has_comment);
    ui.set_context_comment_preview(comment_preview_text.into());
    ui.set_context_has_text_note(has_text_note);
    ui.set_context_text_note_preview(text_note_preview_text.into());
    ui.set_context_has_page_highlights(
        state
            .highlights
            .iter()
            .any(|highlight| highlight.page_index == context.page_index),
    );
    ui.set_context_has_any_highlights(!state.highlights.is_empty());
    ui.set_context_has_page_annotations(
        state
            .strokes
            .iter()
            .any(|stroke| stroke.page_index == context.page_index)
            || state
                .text_notes
                .iter()
                .any(|note| note.page_index == context.page_index),
    );
    ui.set_context_has_any_annotations(!state.strokes.is_empty() || !state.text_notes.is_empty());
    ui.set_has_any_highlights(!state.highlights.is_empty());
}

fn open_context_menu(
    ui: &MainWindow,
    state: &mut AppState,
    side: usize,
    x: f32,
    y: f32,
    menu_x: f32,
    menu_y: f32,
) {
    if state.flip.is_some() || state.session.is_none() {
        return;
    }
    let side = if side == 1 { 1 } else { 0 };
    let Some((page_index, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    let px = x.clamp(0.0, 1.0);
    let py = y.clamp(0.0, 1.0);
    let (anchor_x, anchor_y) = unrotate_point(rotation, px, py);
    state.ensure_page_text(page_index);
    let highlight = find_highlight_at(state, page_index, rotation, px, py);
    let comment = find_comment_at(state, page_index, rotation, px, py);
    let bookmarked = state.bookmarks.contains(&page_index);
    state.context_menu = Some(ContextMenuState {
        side,
        page_index,
        anchor_x,
        anchor_y,
        highlight,
        comment,
        text_note: None,
        bookmarked,
        menu_x,
        menu_y,
    });
    state.selection_drag = None;
    push_context_menu(ui, state);
}

fn context_copy_selection(ui: &MainWindow, state: &mut AppState) {
    close_context_menu(ui, state);
    copy_selection(ui, state);
    sync_auto_tool(ui, state);
}

fn context_rotate(ui: &MainWindow, state: &mut AppState, clockwise: bool) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    rotate_page(ui, state, context.side, clockwise);
}

fn context_apply_color(ui: &MainWindow, state: &mut AppState, kind: i32) {
    let Some(context) = state.context_menu else {
        return;
    };
    let color = highlight_color_from_kind(kind);
    if let Some(index) = context.highlight {
        if let Some((page_index, old_color)) = state
            .highlights
            .get(index)
            .map(|highlight| (highlight.page_index, highlight.color))
        {
            if old_color != color {
                push_undo(state);
                if let Some(highlight) = state.highlights.get_mut(index) {
                    highlight.color = color;
                }
            }
            state.highlight_color = color;
            state.status = format!(
                "Changed highlight on page {} to {}.",
                page_index + 1,
                color.as_key()
            );
            close_context_menu(ui, state);
            save_highlights(state);
            ui.set_status_text(state.status.clone().into());
            push_text_overlays(ui, state);
            return;
        }
    }
    state.highlight_color = color;
    state.status = format!("Highlight color: {}.", color.as_key());
    close_context_menu(ui, state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn context_remove_highlight(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    let Some(index) = context.highlight else {
        return;
    };
    if index < state.highlights.len() {
        push_undo(state);
        let removed = state.highlights.remove(index);
        state.status = format!(
            "Removed {} highlight on page {}.",
            removed.color.as_key(),
            removed.page_index + 1
        );
        state.selection = None;
        state.selection_drag = None;
        save_highlights(state);
        ui.set_status_text(state.status.clone().into());
        push_text_overlays(ui, state);
    }
}

fn remove_page_highlights(highlights: &mut Vec<TextHighlight>, page_index: PageIndex) -> usize {
    let before = highlights.len();
    highlights.retain(|highlight| highlight.page_index != page_index);
    before.saturating_sub(highlights.len())
}

fn context_clear_page_highlights(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    if state
        .highlights
        .iter()
        .any(|highlight| highlight.page_index == context.page_index)
    {
        push_undo(state);
    }
    let removed = remove_page_highlights(&mut state.highlights, context.page_index);
    if removed == 0 {
        state.status = format!("No highlights to clear on page {}.", context.page_index + 1);
        ui.set_status_text(state.status.clone().into());
        return;
    }
    state.status = format!(
        "Cleared {} highlight{} on page {}.",
        removed,
        if removed == 1 { "" } else { "s" },
        context.page_index + 1
    );
    save_highlights(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn clear_all_highlights(ui: &MainWindow, state: &mut AppState) {
    close_context_menu(ui, state);
    if state.highlights.is_empty() {
        state.status = "No highlights to clear in this document.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    }
    let removed = state.highlights.len();
    push_undo(state);
    state.highlights.clear();
    state.status = format!(
        "Cleared all {removed} highlight{} in this document.",
        if removed == 1 { "" } else { "s" }
    );
    save_highlights(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn annotation_snapshot(state: &AppState) -> AnnotationSnapshot {
    AnnotationSnapshot {
        strokes: state.strokes.clone(),
        text_notes: state.text_notes.clone(),
        highlights: state.highlights.clone(),
        next_text_note_id: state.next_text_note_id,
    }
}

fn push_undo(state: &mut AppState) {
    state.undo_stack.push(annotation_snapshot(state));
    if state.undo_stack.len() > 100 {
        let drop = state.undo_stack.len() - 100;
        state.undo_stack.drain(0..drop);
    }
    state.redo_stack.clear();
}

fn restore_annotation_snapshot(state: &mut AppState, snapshot: AnnotationSnapshot) {
    state.strokes = snapshot.strokes;
    state.text_notes = snapshot.text_notes;
    state.highlights = snapshot.highlights;
    state.next_text_note_id = snapshot.next_text_note_id;
    state.selected_text_note = None;
    state.text_note_drag = None;
    state.drawing = None;
}

fn undo_annotations(ui: &MainWindow, state: &mut AppState) {
    close_context_menu(ui, state);
    let Some(snapshot) = state.undo_stack.pop() else {
        state.status = "Nothing to undo.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    state.redo_stack.push(annotation_snapshot(state));
    restore_annotation_snapshot(state, snapshot);
    save_strokes(state);
    save_text_notes(state);
    save_highlights(state);
    state.status = "Undid annotation change.".to_string();
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn redo_annotations(ui: &MainWindow, state: &mut AppState) {
    close_context_menu(ui, state);
    let Some(snapshot) = state.redo_stack.pop() else {
        state.status = "Nothing to redo.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    state.undo_stack.push(annotation_snapshot(state));
    restore_annotation_snapshot(state, snapshot);
    save_strokes(state);
    save_text_notes(state);
    save_highlights(state);
    state.status = "Redid annotation change.".to_string();
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn drawing_begin(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    if state.flip.is_some() || state.tool_mode != TextTool::Draw {
        return;
    }
    let Some((page, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    let (ux, uy) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    state.drawing = Some(PageStroke {
        page_index: page,
        color: state.ink_color,
        width: stroke_width_for_index(state.ink_width_index),
        points: vec![NormalizedPoint::new(ux, uy)],
    });
    push_text_overlays(ui, state);
}

fn drawing_update(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    let Some(page) = state.drawing.as_ref().map(|stroke| stroke.page_index) else {
        return;
    };
    let Some((visible_page, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    if visible_page != page {
        return;
    }
    let (ux, uy) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    let point = NormalizedPoint::new(ux, uy);
    if let Some(drawing) = state.drawing.as_mut() {
        if drawing.points.len() >= 2_000 {
            return;
        }
        if let Some(last) = drawing.points.last() {
            let dx = last.x - point.x;
            let dy = last.y - point.y;
            if dx * dx + dy * dy < 0.0000015 {
                return;
            }
        }
        drawing.points.push(point);
    }
    push_text_overlays(ui, state);
}

fn drawing_end(ui: &MainWindow, state: &mut AppState) {
    let Some(mut drawing) = state.drawing.take() else {
        return;
    };
    if drawing.points.is_empty() {
        push_text_overlays(ui, state);
        return;
    }
    if drawing.points.len() == 1 {
        let first = drawing.points[0];
        drawing
            .points
            .push(NormalizedPoint::new((first.x + 0.002).min(1.0), first.y));
    }
    let page = drawing.page_index;
    push_undo(state);
    state.strokes.push(drawing);
    save_strokes(state);
    state.status = format!("Added a drawing stroke on page {}.", page + 1);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn set_ink_color(ui: &MainWindow, state: &mut AppState, kind: i32) {
    state.ink_color = ink_color_from_kind(kind);
    state.status = format!("Ink color: {}.", state.ink_color.as_key());
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn set_ink_width(ui: &MainWindow, state: &mut AppState, index: i32) {
    state.ink_width_index = index.clamp(0, 2);
    state.status = format!(
        "Ink width: {}.",
        match state.ink_width_index {
            0 => "thin",
            2 => "thick",
            _ => "medium",
        }
    );
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn visible_page_indices(state: &AppState) -> Vec<PageIndex> {
    state
        .session
        .as_ref()
        .map(|session| {
            let reader = session.state();
            if reader.at_front_cover || reader.at_back_cover {
                Vec::new()
            } else {
                reader.visible_pages
            }
        })
        .unwrap_or_default()
}

fn clear_annotations_on_pages(
    ui: &MainWindow,
    state: &mut AppState,
    pages: Option<&[PageIndex]>,
    label: &str,
) {
    let removed = match pages {
        Some(pages) => {
            state
                .strokes
                .iter()
                .filter(|stroke| pages.contains(&stroke.page_index))
                .count()
                + state
                    .text_notes
                    .iter()
                    .filter(|note| pages.contains(&note.page_index))
                    .count()
        }
        None => state.strokes.len() + state.text_notes.len(),
    };
    if removed == 0 {
        state.status = format!("No drawings or text to clear on {label}.");
        ui.set_status_text(state.status.clone().into());
        push_text_overlays(ui, state);
        return;
    }
    push_undo(state);
    match pages {
        Some(pages) => {
            state
                .strokes
                .retain(|stroke| !pages.contains(&stroke.page_index));
            state
                .text_notes
                .retain(|note| !pages.contains(&note.page_index));
        }
        None => {
            state.strokes.clear();
            state.text_notes.clear();
            state.drawing = None;
        }
    }
    state.status = format!(
        "Cleared {removed} annotation{} on {label}.",
        if removed == 1 { "" } else { "s" }
    );
    save_strokes(state);
    save_text_notes(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn clear_page_annotations(ui: &MainWindow, state: &mut AppState) {
    let pages = visible_page_indices(state);
    if pages.is_empty() {
        state.status = "Open the book to clear page annotations.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    }
    clear_annotations_on_pages(ui, state, Some(&pages), "this page");
}

fn clear_all_annotations(ui: &MainWindow, state: &mut AppState) {
    clear_annotations_on_pages(ui, state, None, "this document");
}

fn context_clear_page_annotations(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    let page = context.page_index;
    clear_annotations_on_pages(ui, state, Some(&[page]), &format!("page {}", page + 1));
}

fn context_clear_all_annotations(ui: &MainWindow, state: &mut AppState) {
    close_context_menu(ui, state);
    clear_annotations_on_pages(ui, state, None, "this document");
}

fn delete_text_note_at(ui: &MainWindow, state: &mut AppState, index: usize) {
    if index >= state.text_notes.len() {
        return;
    }
    push_undo(state);
    let removed = state.text_notes.remove(index);
    state.selected_text_note = None;
    state.text_note_drag = None;
    state.text_editor = None;
    state.text_editor_can_delete = false;
    ui.set_text_editor_open(false);
    state.status = format!(
        "Deleted text annotation on page {}.",
        removed.page_index + 1
    );
    save_text_notes(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn open_new_text_editor(
    ui: &MainWindow,
    state: &mut AppState,
    page_index: PageIndex,
    x: f32,
    y: f32,
) {
    let x = x.clamp(0.0, 0.98);
    let y = y.clamp(0.0, 0.98);
    state.text_editor = Some(TextEditorTarget::New { page_index, x, y });
    state.text_editor_can_delete = false;
    ui.set_text_editor_title("Add text".into());
    ui.set_text_editor_context(
        format!(
            "Page {} · at {:.0}%, {:.0}%",
            page_index + 1,
            x * 100.0,
            y * 100.0
        )
        .into(),
    );
    ui.set_text_draft("".into());
    ui.set_text_editor_error("".into());
    ui.set_text_editor_can_delete(false);
    ui.set_text_editor_open(true);
    ui.set_text_editor_focus_tick(ui.get_text_editor_focus_tick().saturating_add(1));
}

fn open_existing_text_editor(ui: &MainWindow, state: &mut AppState, index: usize) {
    let Some(note) = state.text_notes.get(index).cloned() else {
        return;
    };
    state.text_editor = Some(TextEditorTarget::Edit { index });
    state.text_editor_can_delete = true;
    ui.set_text_editor_title("Edit text".into());
    ui.set_text_editor_context(format!("Page {}", note.page_index + 1).into());
    ui.set_text_draft(note.text.into());
    ui.set_text_editor_error("".into());
    ui.set_text_editor_can_delete(true);
    ui.set_text_editor_open(true);
    ui.set_text_editor_focus_tick(ui.get_text_editor_focus_tick().saturating_add(1));
}

fn cancel_text_editor(ui: &MainWindow, state: &mut AppState) {
    state.text_editor = None;
    state.text_editor_can_delete = false;
    ui.set_text_editor_open(false);
    ui.set_text_editor_can_delete(false);
}

fn save_text_editor(ui: &MainWindow, state: &mut AppState, text: &str) {
    let Some(target) = state.text_editor else {
        cancel_text_editor(ui, state);
        return;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        ui.set_text_editor_error("Write some text before saving.".into());
        return;
    }
    push_undo(state);
    match target {
        TextEditorTarget::New { page_index, x, y } => {
            let id = state.next_text_note_id;
            state.next_text_note_id = state.next_text_note_id.saturating_add(1);
            let color = state.ink_color;
            let size = text_size_for_index(state.ink_width_index);
            state.text_notes.push(PageTextAnnotation {
                id,
                page_index,
                x,
                y,
                text: trimmed.to_string(),
                color,
                size,
            });
            state.status = format!("Added text annotation on page {}.", page_index + 1);
        }
        TextEditorTarget::Edit { index } => {
            if let Some(note) = state.text_notes.get_mut(index) {
                note.text = trimmed.to_string();
                let page_index = note.page_index;
                state.status = format!("Updated text annotation on page {}.", page_index + 1);
            }
        }
    }
    state.text_editor = None;
    state.text_editor_can_delete = false;
    ui.set_text_editor_open(false);
    ui.set_text_editor_can_delete(false);
    save_text_notes(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn delete_text_editor_target(ui: &MainWindow, state: &mut AppState) {
    let Some(TextEditorTarget::Edit { index }) = state.text_editor else {
        cancel_text_editor(ui, state);
        return;
    };
    delete_text_note_at(ui, state, index);
}

fn place_text(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    if state.flip.is_some() {
        return;
    }
    let side = if side == 1 { 1 } else { 0 };
    let Some((page_index, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    let (anchor_x, anchor_y) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    open_new_text_editor(ui, state, page_index, anchor_x, anchor_y);
}

fn context_add_text(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    open_new_text_editor(
        ui,
        state,
        context.page_index,
        context.anchor_x,
        context.anchor_y,
    );
}

fn context_edit_text_note(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    let Some(index) = context.text_note else {
        return;
    };
    open_existing_text_editor(ui, state, index);
}

fn context_delete_text_note(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    let Some(index) = context.text_note else {
        return;
    };
    delete_text_note_at(ui, state, index);
}

fn select_text_note(ui: &MainWindow, state: &mut AppState, index: i32) {
    let Ok(index) = usize::try_from(index) else {
        state.selected_text_note = None;
        ui.set_selected_text_note(-1);
        return;
    };
    if index >= state.text_notes.len() {
        state.selected_text_note = None;
        ui.set_selected_text_note(-1);
        return;
    }
    state.selected_text_note = Some(index);
    ui.set_selected_text_note(i32::try_from(index).unwrap_or(-1));
}

fn drag_text_note(ui: &MainWindow, state: &mut AppState, index: i32, x: f32, y: f32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let Some(page_index) = state.text_notes.get(index).map(|note| note.page_index) else {
        return;
    };
    let Some(rotation) = state.session.as_ref().and_then(|session| {
        let reader = session.state();
        if reader.at_front_cover || reader.at_back_cover {
            return None;
        }
        let side = reader
            .visible_pages
            .iter()
            .position(|page| *page == page_index)?;
        Some(
            reader
                .visible_page_rotations
                .get(side)
                .copied()
                .unwrap_or(0),
        )
    }) else {
        return;
    };
    let (unrotated_x, unrotated_y) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    let nx = unrotated_x.clamp(0.0, 0.98);
    let ny = unrotated_y.clamp(0.0, 0.98);
    let note = state.text_notes[index].clone();
    state.selected_text_note = Some(index);
    ui.set_selected_text_note(i32::try_from(index).unwrap_or(-1));
    if (note.x - nx).abs() < 1e-5 && (note.y - ny).abs() < 1e-5 {
        return;
    }
    if state.text_note_drag != Some(index) {
        push_undo(state);
        state.text_note_drag = Some(index);
        ui.set_can_undo(!state.undo_stack.is_empty());
        ui.set_can_redo(!state.redo_stack.is_empty());
    }
    if let Some(entry) = state.text_notes.get_mut(index) {
        entry.x = nx;
        entry.y = ny;
    }
    // Slint previews the drag locally; the model is only refreshed on release
    // so pointer grab on the note's TouchArea stays intact throughout.
}

fn end_text_note_drag(ui: &MainWindow, state: &mut AppState) {
    if let Some(index) = state.text_note_drag.take() {
        save_text_notes(state);
        if let Some(page_index) = state.text_notes.get(index).map(|note| note.page_index) {
            state.status = format!("Moved text annotation on page {}.", page_index + 1);
            ui.set_status_text(state.status.clone().into());
        }
        push_text_overlays(ui, state);
    }
}

fn open_text_note_context(
    ui: &MainWindow,
    state: &mut AppState,
    index: i32,
    abs_x: f32,
    abs_y: f32,
) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let Some(note) = state.text_notes.get(index).cloned() else {
        return;
    };
    if state.flip.is_some() || state.session.is_none() {
        return;
    }
    let visible = visible_page_indices(state);
    let side = visible
        .iter()
        .position(|page| *page == note.page_index)
        .unwrap_or(0);
    state.selected_text_note = Some(index);
    ui.set_selected_text_note(i32::try_from(index).unwrap_or(-1));
    let bookmarked = state.bookmarks.contains(&note.page_index);
    state.context_menu = Some(ContextMenuState {
        side,
        page_index: note.page_index,
        anchor_x: note.x,
        anchor_y: note.y,
        highlight: None,
        comment: None,
        text_note: Some(index),
        bookmarked,
        menu_x: abs_x,
        menu_y: abs_y,
    });
    push_context_menu(ui, state);
}

fn page_for_image_action(state: &AppState, explicit: Option<PageIndex>) -> Option<PageIndex> {
    if let Some(page) = explicit {
        return Some(page);
    }
    let reader = state.session.as_ref()?.state();
    if reader.page_count == 0 {
        return None;
    }
    if reader.at_front_cover {
        return Some(reader.front_cover_page.unwrap_or(0));
    }
    if reader.at_back_cover {
        return Some(
            reader
                .back_cover_page
                .unwrap_or_else(|| reader.page_count.saturating_sub(1)),
        );
    }
    reader.visible_pages.first().copied()
}

fn copy_page_image(ui: &MainWindow, state: &mut AppState, explicit: Option<PageIndex>) {
    let Some(page) = page_for_image_action(state, explicit) else {
        state.status = "Open a PDF page before copying an image.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let rotation = state.page_rotation(page);
    match state.render_page_rgba(page, rotation) {
        Ok((width, height, pixels)) => {
            match state.clipboard.set_image_rgba(width, height, &pixels) {
                Ok(()) => {
                    state.status = format!(
                        "Copied page {} as a {width}×{height} image to the clipboard.",
                        page + 1
                    )
                }
                Err(error) => state.status = format!("Could not copy page image: {error}"),
            }
        }
        Err(error) => state.status = format!("Could not render page image: {error}"),
    }
    ui.set_status_text(state.status.clone().into());
}

fn prepare_page_image(
    state: &mut AppState,
    explicit: Option<PageIndex>,
) -> Result<(PageIndex, String, u32, u32, Vec<u8>), String> {
    let Some(page) = page_for_image_action(state, explicit) else {
        return Err("Open a PDF page before exporting an image.".to_string());
    };
    let rotation = state.page_rotation(page);
    let (width, height, pixels) = state
        .render_page_rgba(page, rotation)
        .map_err(|error| format!("Could not render page image: {error}"))?;
    let base: String = state
        .title
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == ' ' || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let base = base.trim().trim_matches('-');
    let base = if base.is_empty() { "pustaka" } else { base };
    let name = format!("{base}-page-{}.png", page + 1);
    Ok((page, name, width, height, pixels))
}

fn begin_export_page_image(
    ui: &MainWindow,
    state: &Rc<RefCell<AppState>>,
    explicit: Option<PageIndex>,
    from_context: bool,
) {
    let context_page = if from_context {
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        let Some(context) = state.context_menu else {
            return;
        };
        let page = context.page_index;
        close_context_menu(ui, &mut state);
        Some(page)
    } else {
        explicit
    };
    let prepared = {
        let Ok(mut state) = state.try_borrow_mut() else {
            return;
        };
        prepare_page_image(&mut state, context_page)
    };
    let (page, default_name, width, height, pixels) = match prepared {
        Ok(prepared) => prepared,
        Err(message) => {
            if let Ok(mut state) = state.try_borrow_mut() {
                state.status = message;
                ui.set_status_text(state.status.clone().into());
            }
            return;
        }
    };
    let dialog = {
        let Ok(state) = state.try_borrow() else {
            return;
        };
        state.dialog
    };
    let Some(path) = dialog.save_png(&default_name) else {
        return;
    };
    if let Ok(mut state) = state.try_borrow_mut() {
        match write_png_file(&path, width, height, &pixels) {
            Ok(()) => {
                state.status = format!(
                    "Exported page {} to {} ({width}×{height} PNG).",
                    page + 1,
                    path.display()
                );
            }
            Err(error) => {
                state.status = format!("Could not export page image: {error}");
            }
        }
        ui.set_status_text(state.status.clone().into());
    }
}

fn context_copy_page_image(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    let page = context.page_index;
    close_context_menu(ui, state);
    copy_page_image(ui, state, Some(page));
}

fn toggle_pdf_covers(ui: &MainWindow, state: &mut AppState) {
    let enabled = !state.preferences.cover_pages_from_pdf();
    state.preferences.set_cover_pages_from_pdf(enabled);
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save settings: {error}");
        ui.set_status_text(state.status.clone().into());
        return;
    }
    if let Some(session) = state.session.as_mut() {
        session.dispatch(ReaderAction::SetPdfCoverPages(enabled));
    }
    state.status = if enabled {
        "PDF first and last pages now render as the physical hardcovers."
    } else {
        "Synthetic metadata hardcovers restored."
    }
    .to_string();
    refresh(ui, state);
}

fn set_presentation_mode(ui: &MainWindow, state: &mut AppState, enabled: bool) {
    if enabled {
        if state.session.is_none() {
            state.status = "Open a PDF first, then start presentation mode.".to_string();
            ui.set_status_text(state.status.clone().into());
            return;
        }
        if state.presentation_mode {
            return;
        }
        if state.search.open {
            close_search(ui, state);
        }
        close_context_menu(ui, state);
        state.comments_open = false;
        ui.set_comments_open(false);
        close_toc_drawer(ui, state);
        ui.set_settings_open(false);
        ui.set_show_about(false);
        ui.set_show_dock_menu(false);
        ui.set_show_rotate_menu(false);
        ui.set_print_open(false);
        state.presentation_prev_fullscreen = ui.window().is_fullscreen();
        state.presentation_mode = true;
        state.presentation_annotations = true;
        ui.set_presentation_mode(true);
        ui.set_presentation_annotations(true);
        if state.tool_mode != TextTool::Read {
            set_tool(ui, state, 0);
        }
        ui.window().set_fullscreen(true);
        ui.set_is_fullscreen(true);
        state.last_fullscreen = true;
        state.status =
            "Presentation mode: arrows/Space turn pages; use the bar to annotate; Esc exits."
                .to_string();
    } else {
        if !state.presentation_mode {
            return;
        }
        state.presentation_mode = false;
        ui.set_presentation_mode(false);
        if !state.presentation_prev_fullscreen {
            ui.window().set_fullscreen(false);
            ui.set_is_fullscreen(false);
            state.last_fullscreen = false;
        }
        state.presentation_prev_fullscreen = false;
        state.status = "Exited presentation mode.".to_string();
    }
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn toggle_presentation(ui: &MainWindow, state: &mut AppState) {
    let enabled = !state.presentation_mode;
    set_presentation_mode(ui, state, enabled);
}

fn toggle_presentation_annotations(ui: &MainWindow, state: &mut AppState) {
    state.presentation_annotations = !state.presentation_annotations;
    ui.set_presentation_annotations(state.presentation_annotations);
    state.status = if state.presentation_annotations {
        "Presentation annotations visible.".to_string()
    } else {
        "Presentation annotations hidden.".to_string()
    };
    ui.set_status_text(state.status.clone().into());
}

fn open_new_comment_editor(
    ui: &MainWindow,
    state: &mut AppState,
    page_index: PageIndex,
    x: f32,
    y: f32,
) {
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(0.0, 1.0);
    state.comment_editor = Some(CommentEditorTarget::New { page_index, x, y });
    ui.set_comment_editor_title("Add comment".into());
    ui.set_comment_editor_context(
        format!(
            "Page {} · at {:.0}%, {:.0}%",
            page_index + 1,
            x * 100.0,
            y * 100.0
        )
        .into(),
    );
    ui.set_comment_draft("".into());
    ui.set_comment_editor_error("".into());
    ui.set_comment_editor_open(true);
    ui.set_comment_editor_focus_tick(ui.get_comment_editor_focus_tick().saturating_add(1));
}

fn open_existing_comment_editor(ui: &MainWindow, state: &mut AppState, index: usize) {
    let Some(comment) = state.comments.get(index).cloned() else {
        return;
    };
    state.comment_editor = Some(CommentEditorTarget::Edit { index });
    ui.set_comment_editor_title("Edit comment".into());
    ui.set_comment_editor_context(
        format!(
            "Page {} · at {:.0}%, {:.0}%",
            comment.page_index + 1,
            comment.x * 100.0,
            comment.y * 100.0
        )
        .into(),
    );
    ui.set_comment_draft(comment.text.into());
    ui.set_comment_editor_error("".into());
    ui.set_comment_editor_open(true);
    ui.set_comment_editor_focus_tick(ui.get_comment_editor_focus_tick().saturating_add(1));
}

fn cancel_comment_editor(ui: &MainWindow, state: &mut AppState) {
    state.comment_editor = None;
    ui.set_comment_editor_open(false);
}

fn save_comment_editor(ui: &MainWindow, state: &mut AppState, text: &str) {
    let text = text.trim().to_string();
    if text.is_empty() {
        ui.set_comment_editor_error("Write a comment before saving.".into());
        return;
    }
    let Some(target) = state.comment_editor else {
        return;
    };
    match target {
        CommentEditorTarget::New { page_index, x, y } => {
            let id = state.next_comment_id.max(1);
            state.next_comment_id = id.saturating_add(1);
            state.comments.push(PageComment {
                id,
                page_index,
                x,
                y,
                text,
            });
            state.status = format!("Added comment on page {}.", page_index + 1);
        }
        CommentEditorTarget::Edit { index } => {
            let Some(comment) = state.comments.get_mut(index) else {
                cancel_comment_editor(ui, state);
                return;
            };
            comment.text = text;
            state.status = format!("Updated comment on page {}.", comment.page_index + 1);
        }
    }
    state.comment_editor = None;
    ui.set_comment_editor_open(false);
    save_comments(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn delete_comment(ui: &MainWindow, state: &mut AppState, index: usize) {
    let Some(comment) = state.comments.get(index).cloned() else {
        return;
    };
    state.comments.remove(index);
    if state.comment_editor.is_some() {
        state.comment_editor = None;
        ui.set_comment_editor_open(false);
    }
    state.status = format!("Removed comment from page {}.", comment.page_index + 1);
    save_comments(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn place_comment(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    if state.flip.is_some() {
        return;
    }
    let side = if side == 1 { 1 } else { 0 };
    let Some((page_index, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    let (anchor_x, anchor_y) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    open_new_comment_editor(ui, state, page_index, anchor_x, anchor_y);
}

fn context_add_comment(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    open_new_comment_editor(
        ui,
        state,
        context.page_index,
        context.anchor_x,
        context.anchor_y,
    );
}

fn context_edit_comment(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    if let Some(index) = context.comment {
        open_existing_comment_editor(ui, state, index);
    }
}

fn context_delete_comment(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    if let Some(index) = context.comment {
        delete_comment(ui, state, index);
    }
}

fn toggle_comments_panel(ui: &MainWindow, state: &mut AppState) {
    state.comments_open = !state.comments_open;
    if state.comments_open && state.search.open {
        close_search(ui, state);
    }
    if state.comments_open && state.toc_open {
        close_toc_drawer(ui, state);
    }
    ui.set_comments_open(state.comments_open);
    if state.comments_open {
        push_comments(ui, state);
    }
}

fn go_to_comment(ui: &MainWindow, state: &mut AppState, index: usize) {
    let Some(comment) = state.comments.get(index) else {
        return;
    };
    let page_index = comment.page_index;
    close_context_menu(ui, state);
    state.flip = None;
    if let Some(session) = state.session.as_mut() {
        session.dispatch(ReaderAction::GoToPage(page_index));
    }
    refresh(ui, state);
}

fn caret_at(state: &mut AppState, page: PageIndex, rotation: u16, x: f32, y: f32) -> usize {
    let (bx, by) = unrotate_point(rotation, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    state
        .ensure_page_text(page)
        .map(|text| text.caret_index_at(bx, by))
        .unwrap_or(0)
}

fn selection_begin(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    if state.flip.is_some() || !matches!(state.tool_mode, TextTool::Select | TextTool::Highlight) {
        return;
    }
    let Some((page, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    let px = x.clamp(0.0, 1.0);
    let py = y.clamp(0.0, 1.0);
    let caret = caret_at(state, page, rotation, px, py);
    let candidate_removal = if state.tool_mode == TextTool::Highlight {
        find_highlight_at(state, page, rotation, px, py)
    } else {
        None
    };
    state.selection = Some(TextSelection {
        page_index: page,
        range: TextRange {
            start: caret,
            end: caret,
        },
    });
    state.selection_drag = Some(SelectionDrag {
        page_index: page,
        side,
        anchor: caret,
        focus: caret,
        moved: false,
        candidate_removal,
    });
    push_text_overlays(ui, state);
}

fn selection_update(ui: &MainWindow, state: &mut AppState, side: usize, x: f32, y: f32) {
    let Some(mut drag) = state.selection_drag else {
        return;
    };
    let Some((page, rotation)) = visible_page_for_side(state, side) else {
        return;
    };
    if page != drag.page_index {
        return;
    }
    let caret = caret_at(state, page, rotation, x, y);
    if caret != drag.focus {
        drag.focus = caret;
        drag.moved = true;
    }
    drag.side = side;
    state.selection_drag = Some(drag);
    if let Some(selection) = state.selection.as_mut() {
        if selection.page_index == page {
            selection.range = TextRange::new(drag.anchor, caret);
        }
    }
    push_text_overlays(ui, state);
}

fn selection_end(ui: &MainWindow, state: &mut AppState) {
    let Some(drag) = state.selection_drag.take() else {
        return;
    };
    let selection = state.selection;
    if state.tool_mode == TextTool::Highlight {
        if let Some(selection) = selection.filter(|selection| !selection.range.is_empty()) {
            let color = state.highlight_color;
            upsert_highlight(state, selection.page_index, selection.range, color);
            state.selection = None;
            state.status = format!(
                "Applied {} highlight on page {} ({} characters).",
                color.as_key(),
                selection.page_index + 1,
                selection.range.len()
            );
            ui.set_status_text(state.status.clone().into());
            save_highlights(state);
        } else if let Some(index) = drag.candidate_removal {
            if index < state.highlights.len() {
                let removed = state.highlights.remove(index);
                state.status = format!(
                    "Removed {} highlight on page {}.",
                    removed.color.as_key(),
                    removed.page_index + 1
                );
                ui.set_status_text(state.status.clone().into());
                save_highlights(state);
            }
            state.selection = None;
        } else {
            state.selection = None;
        }
    } else if let Some(selection) = selection.filter(|selection| !selection.range.is_empty()) {
        state.status = format!(
            "Selected {} characters. Press Ctrl/Cmd+C to copy or use Highlight.",
            selection.range.len()
        );
        ui.set_status_text(state.status.clone().into());
    } else {
        state.selection = None;
    }
    sync_auto_tool(ui, state);
    push_text_overlays(ui, state);
}

fn clear_selection(ui: &MainWindow, state: &mut AppState) {
    state.selection = None;
    state.selection_drag = None;
    sync_auto_tool(ui, state);
    push_text_overlays(ui, state);
}

fn copy_selection(ui: &MainWindow, state: &mut AppState) {
    let Some(selection) = state
        .selection
        .filter(|selection| !selection.range.is_empty())
    else {
        state.status = "Select text on a page first, then copy.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let text = state
        .page_texts
        .get(&selection.page_index)
        .map(|page| page.selection_text(selection.range))
        .unwrap_or_default();
    if text.is_empty() {
        state.status = "The selection contains no copyable text.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    }
    match state.clipboard.set_text(&text) {
        Ok(()) => {
            state.status = format!(
                "Copied {} character{} to the clipboard.",
                text.chars().count(),
                if text.chars().count() == 1 { "" } else { "s" }
            );
        }
        Err(error) => {
            state.status = format!("Could not copy text: {error}");
        }
    }
    ui.set_status_text(state.status.clone().into());
}

fn highlight_selection(ui: &MainWindow, state: &mut AppState) {
    let Some(selection) = state
        .selection
        .filter(|selection| !selection.range.is_empty())
    else {
        state.status = "Select text on a page first, then highlight it.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let color = state.highlight_color;
    push_undo(state);
    upsert_highlight(state, selection.page_index, selection.range, color);
    state.selection = None;
    state.selection_drag = None;
    // Disarm before writing the action status so the applied highlight
    // message is not replaced by the reading-mode status.
    sync_auto_tool(ui, state);
    state.status = format!(
        "Applied {} highlight on page {} ({} characters).",
        color.as_key(),
        selection.page_index + 1,
        selection.range.len()
    );
    ui.set_status_text(state.status.clone().into());
    save_highlights(state);
    push_text_overlays(ui, state);
}

/// Add a highlight, or recolor an existing highlight that covers the exact
/// same page range so repeated highlights do not stack duplicate rectangles.
/// Returns true when an existing highlight was recolored in place.
fn upsert_highlight_in(
    highlights: &mut Vec<TextHighlight>,
    page_index: PageIndex,
    range: TextRange,
    color: HighlightColor,
) -> bool {
    if let Some(existing) = highlights
        .iter_mut()
        .find(|highlight| highlight.page_index == page_index && highlight.range == range)
    {
        existing.color = color;
        return true;
    }
    highlights.push(TextHighlight {
        page_index,
        range,
        color,
    });
    false
}

fn upsert_highlight(
    state: &mut AppState,
    page_index: PageIndex,
    range: TextRange,
    color: HighlightColor,
) {
    upsert_highlight_in(&mut state.highlights, page_index, range, color);
}

fn set_tool(ui: &MainWindow, state: &mut AppState, tool_id: i32) {
    let tool = match tool_id {
        1 => TextTool::Select,
        2 => TextTool::Highlight,
        3 => TextTool::Comment,
        4 => TextTool::Draw,
        5 => TextTool::Text,
        _ => TextTool::Read,
    };
    if state.tool_mode != tool {
        state.tool_mode = tool;
        state.selection = None;
        state.selection_drag = None;
        state.drawing = None;
        state.status = match tool {
            TextTool::Read => "Reading mode: click page corners or edges to turn pages.",
            TextTool::Select => "Select tool: drag across page text, then copy or highlight.",
            TextTool::Highlight => {
                "Highlight tool: drag across text to highlight; right-click a highlight to recolor or remove it."
            }
            TextTool::Comment => {
                "Comment tool: click a page to attach a comment; click a marker to edit it."
            }
            TextTool::Draw => {
                "Draw tool: drag on a page to draw; choose ink color and width in the ink bar."
            }
            TextTool::Text => {
                "Text tool: click a page to add a text box; click an existing text box to edit it."
            }
        }
        .to_string();
        ui.set_status_text(state.status.clone().into());
    }
    push_text_overlays(ui, state);
}

fn has_active_selection(state: &AppState) -> bool {
    state
        .selection
        .is_some_and(|selection| !selection.range.is_empty())
}

/// If the Select tool was hover-armed and the pointer is off the page, disarm
/// it once there is no active selection anymore. While a selection is alive
/// the tool stays armed so the floating Copy/Highlight bar remains reachable.
fn sync_auto_tool(ui: &MainWindow, state: &mut AppState) {
    if state.auto_tool
        && !state.page_hovered
        && !has_active_selection(state)
        && state.context_menu.is_none()
    {
        state.auto_tool = false;
        set_tool(ui, state, 0);
    }
}

fn set_highlight_color(ui: &MainWindow, state: &mut AppState, kind: i32) {
    let color = highlight_color_from_kind(kind);
    state.highlight_color = color;
    state.status = format!("Highlight color: {}.", color.as_key());
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

/// Index of the ready Flipbook Reader entry (the welcome page's default).
fn reader_tool_index() -> usize {
    TOOL_CATALOG.iter().position(|tool| tool.ready).unwrap_or(0)
}

/// Tools-menu activation: leave an open document first, then select the tool.
fn open_tool_from_menu(ui: &MainWindow, state: &mut AppState, index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    if TOOL_CATALOG.get(index).is_none() {
        return;
    }
    if state.session.is_some() {
        close_document(ui, state);
    }
    open_tool_placeholder(ui, state, index as i32);
}

fn set_sound_volume(ui: &MainWindow, state: &mut AppState, percent: f32) {
    let volume = percent.round().clamp(0.0, 100.0) as u8;
    state.preferences.set_sound_volume(volume);
    state.sound.set_volume(f32::from(volume) / 100.0);
    ui.set_sound_volume(i32::from(volume));
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save settings: {error}");
        ui.set_status_text(state.status.clone().into());
    }
}

/// Select a tool in the tools pane. Tools behave like tabs: selecting the
/// already-selected tool keeps it selected instead of toggling it off. The
/// ready reader tool shows the recent-documents page (the default).
fn open_tool_placeholder(ui: &MainWindow, state: &mut AppState, index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let Some(tool) = TOOL_CATALOG.get(index) else {
        return;
    };
    state.active_tool = Some(index);
    ui.set_active_tool_index(i32::try_from(index).unwrap_or(-1));
    if tool.ready {
        ui.set_tool_page_open(false);
        return;
    }
    let features: Vec<SharedString> = tool
        .features
        .iter()
        .map(|feature| SharedString::from(*feature))
        .collect();
    ui.set_tool_page_open(true);
    ui.set_tool_page_title(tool.title.into());
    ui.set_tool_page_category(tool.category.into());
    ui.set_tool_page_description(tool.description.into());
    ui.set_tool_page_features(ModelRc::new(VecModel::from(features)));
}

/// Return to the reader's default page and select its tool entry.
fn close_tool_placeholder(ui: &MainWindow, state: &mut AppState) {
    let reader = reader_tool_index();
    state.active_tool = Some(reader);
    ui.set_tool_page_open(false);
    ui.set_active_tool_index(i32::try_from(reader).unwrap_or(0));
}

fn push_tools(ui: &MainWindow) {
    let tools: Vec<ToolItem> = TOOL_CATALOG
        .iter()
        .map(|tool| ToolItem {
            title: tool.title.into(),
            description: tool.description.into(),
            badge: if tool.ready { "Ready" } else { "Soon" }.into(),
            category: tool.category.into(),
            ready: tool.ready,
            icon: tool.icon.into(),
        })
        .collect();
    ui.set_tools(ModelRc::new(VecModel::from(tools)));
}

fn push_search_ui(ui: &MainWindow, state: &AppState) {
    let results: Vec<SearchResult> = state
        .search
        .matches
        .iter()
        .map(|found| SearchResult {
            page: format!("Page {}", found.page_index + 1).into(),
            snippet: if found.snippet.trim().is_empty() {
                "Match on this page".into()
            } else {
                found.snippet.clone().into()
            },
        })
        .collect();
    ui.set_search_open(state.search.open);
    ui.set_search_match_case(state.search.options.match_case);
    ui.set_search_whole_word(state.search.options.match_whole_word);
    ui.set_search_summary(search_summary(&state.search).into());
    ui.set_search_active(
        state
            .search
            .active
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1),
    );
    let has_matches = !state.search.matches.is_empty();
    ui.set_search_can_prev(has_matches);
    ui.set_search_can_next(has_matches);
    ui.set_search_results(ModelRc::new(VecModel::from(results)));
    push_highlights(ui, state);
}

fn reset_search(ui: &MainWindow, state: &mut AppState) {
    state.search = SearchState::default();
    ui.set_search_query("".into());
    ui.set_search_open(false);
    ui.set_search_input_focused(false);
    ui.set_search_match_case(false);
    ui.set_search_whole_word(false);
    ui.set_search_summary("Type to search this document.".into());
    ui.set_search_active(-1);
    ui.set_search_can_prev(false);
    ui.set_search_can_next(false);
    ui.set_search_results(ModelRc::new(VecModel::from(Vec::<SearchResult>::new())));
    ui.set_left_highlights(ModelRc::new(VecModel::from(Vec::<HighlightRect>::new())));
    ui.set_right_highlights(ModelRc::new(VecModel::from(Vec::<HighlightRect>::new())));
}

fn open_search(ui: &MainWindow, state: &mut AppState) {
    if state.session.is_none() {
        return;
    }
    if state.comments_open {
        state.comments_open = false;
        ui.set_comments_open(false);
    }
    if state.toc_open {
        close_toc_drawer(ui, state);
    }
    state.search.open = true;
    ui.set_search_open(true);
    ui.set_search_focus_tick(ui.get_search_focus_tick().saturating_add(1));
    push_search_ui(ui, state);
}

fn close_search(ui: &MainWindow, state: &mut AppState) {
    if !state.search.open {
        return;
    }
    state.search.open = false;
    ui.set_search_input_focused(false);
    push_search_ui(ui, state);
}

fn focus_search_match(ui: &MainWindow, state: &mut AppState, index: usize) {
    if index >= state.search.matches.len() {
        return;
    }
    state.search.active = Some(index);
    state.search.active_visited = true;
    let page_index = state.search.matches[index].page_index;

    // Jumping directly avoids a page-turn animation while the user steps
    // through hits; cancel any in-flight flip first.
    state.flip = None;
    if let Some(session) = state.session.as_mut() {
        session.dispatch(ReaderAction::GoToPage(page_index));
    }
    push_search_ui(ui, state);
    refresh(ui, state);
}

fn step_search(ui: &MainWindow, state: &mut AppState, forward: bool) {
    let count = state.search.matches.len();
    if count == 0 {
        return;
    }
    let index = if !state.search.active_visited {
        if forward {
            0
        } else {
            count - 1
        }
    } else {
        let current = state
            .search
            .active
            .unwrap_or(if forward { 0 } else { count - 1 });
        if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        }
    };
    focus_search_match(ui, state, index);
}

fn default_viewport() -> Viewport {
    Viewport {
        width_px: 1180.0,
        height_px: 764.0,
    }
}

fn render_dimensions(page_info: &PageInfo, extra_rotation: u16) -> (u32, u32) {
    let aspect = page_info
        .aspect_ratio_with_extra_rotation(extra_rotation)
        .clamp(0.05, 20.0);
    if aspect >= 1.0 {
        (
            PAGE_RENDER_LONG_EDGE.round() as u32,
            (PAGE_RENDER_LONG_EDGE / aspect).round().max(1.0) as u32,
        )
    } else {
        (
            (PAGE_RENDER_LONG_EDGE * aspect).round().max(1.0) as u32,
            PAGE_RENDER_LONG_EDGE.round() as u32,
        )
    }
}

fn to_image(page: &RenderedPage) -> Image {
    let buffer =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&page.pixels, page.width, page.height);
    Image::from_rgba8(buffer)
}

/// Sample the median color around a rendered cover page's border so the
/// generated hardcover rim, spine, and board edges blend with the PDF page
/// instead of showing the default leather palette.
fn cover_tint_from_image(image: &Image) -> Option<Color> {
    let buffer = image.to_rgba8()?;
    let width = buffer.width();
    let height = buffer.height();
    if width == 0 || height == 0 {
        return None;
    }
    let pixels = buffer.as_slice();
    let inset_x = (width / 64).max(1).min(width / 2);
    let inset_y = (height / 64).max(1).min(height / 2);
    let stride_x = (width / 64).max(1);
    let stride_y = (height / 64).max(1);
    let mut samples: Vec<(u8, u8, u8)> = Vec::new();
    let mut push = |x: u32, y: u32| {
        let pixel = pixels[(y * width + x) as usize];
        if pixel.a > 0 {
            samples.push((pixel.r, pixel.g, pixel.b));
        }
    };

    let left = inset_x.min(width - 1);
    let right = (width - 1 - inset_x).max(left);
    let top = inset_y.min(height - 1);
    let bottom = (height - 1 - inset_y).max(top);
    let mut x = left;
    while x <= right {
        push(x, top);
        push(x, bottom);
        x = x.saturating_add(stride_x);
    }
    let mut y = top;
    while y <= bottom {
        push(left, y);
        push(right, y);
        y = y.saturating_add(stride_y);
    }
    if samples.is_empty() {
        return None;
    }
    let median = |channel: fn(&(u8, u8, u8)) -> u8| {
        let mut values: Vec<u8> = samples.iter().map(channel).collect();
        values.sort_unstable();
        values[values.len() / 2]
    };
    Some(Color::from_rgb_u8(
        median(|p| p.0),
        median(|p| p.1),
        median(|p| p.2),
    ))
}

fn viewport_from(ui: &MainWindow) -> Viewport {
    let size = ui.window().size();
    let scale = ui.window().scale_factor().max(0.1);
    Viewport {
        width_px: size.width as f32 / scale,
        height_px: size.height as f32 / scale,
    }
}

/// Push the welcome-page recent document list into the UI.
fn refresh_welcome(ui: &MainWindow, state: &mut AppState) {
    let mut targets = Vec::new();
    let mut docs = Vec::new();

    // The bundled sample is always the default recent item.
    targets.push(WelcomeTarget::Demo);
    docs.push(RecentDocument {
        title: "Pustaka Demo Document".into(),
        detail: "Built-in sample PDF · 12 pages".into(),
        badge: "Sample".into(),
    });

    for path in state.recent.entries().iter().take(4) {
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Untitled document".to_string());
        targets.push(WelcomeTarget::Path(path.clone()));
        docs.push(RecentDocument {
            title: title.into(),
            detail: path.to_string_lossy().into_owned().into(),
            badge: "".into(),
        });
    }

    state.welcome_targets = targets;
    ui.set_recent_documents(ModelRc::new(VecModel::from(docs)));
    push_workspace_ui(ui, state);
}

/// Push session/engine state into the UI.
pub fn refresh(ui: &MainWindow, state: &mut AppState) {
    // Keep the context menu open across refreshes; it is dismissed by explicit
    // user actions (outside click / menu action) rather than incidental redraws.
    let keep_context_menu = state.context_menu.is_some();
    ui.set_app_version(format!("v{}", env!("CARGO_PKG_VERSION")).into());
    ui.set_app_license(env!("CARGO_PKG_LICENSE").into());
    ui.set_app_repository("github.com/ajaysinghnp/Pustaka".into());
    ui.set_sound_enabled(state.preferences.sound_enabled());
    ui.set_sound_volume(i32::from(state.preferences.sound_volume()));
    ui.set_tools_pane_compact(state.preferences.tools_pane_compact());
    ui.set_flip_fast(state.preferences.flip_fast());
    ui.set_cover_pages_from_pdf(state.preferences.cover_pages_from_pdf());
    ui.set_presentation_mode(state.presentation_mode);
    ui.set_presentation_annotations(state.presentation_annotations);
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        state.comments_open = false;
        state.comment_editor = None;
        clear_toc_ui(ui, state);
        ui.set_comments_open(false);
        ui.set_comment_editor_open(false);
        ui.set_text_editor_open(false);
        ui.set_front_cover_image(Image::default());
        ui.set_back_cover_image(Image::default());
        ui.set_front_cover_tint(DEFAULT_COVER_TINT);
        ui.set_back_cover_tint(DEFAULT_COVER_TINT);
        ui.set_welcome(true);
        ui.set_doc_title("Pustaka".into());
        ui.set_doc_author("".into());
        ui.set_doc_meta("".into());
        ui.set_status_text(state.status.clone().into());
        ui.set_can_prev(false);
        ui.set_can_next(false);
        ui.set_page_label("— / —".into());
        ui.set_page_input("1".into());
        ui.set_spread(false);
        ui.set_has_right_page(false);
        ui.set_flipping(false);
        ui.set_single_turn(false);
        ui.set_cover_opening(false);
        ui.set_cover_closing(false);
        ui.set_back_opening(false);
        ui.set_back_closing(false);
        ui.set_at_cover(false);
        ui.set_at_back_cover(false);
        ui.set_peek_next_cover(false);
        ui.set_peek_prev_cover(false);
        push_highlights(ui, state);
        push_text_overlays(ui, state);
        push_rotation_ui(ui, state);
        refresh_welcome(ui, state);
        if keep_context_menu {
            close_context_menu(ui, state);
        }
        return;
    };

    ui.set_welcome(false);
    ui.set_spread(reader.spread);
    ui.set_has_right_page(
        reader.spread
            && reader.visible_pages.len() > 1
            && !reader.at_front_cover
            && !reader.at_back_cover,
    );
    ui.set_doc_author(state.author.clone().into());
    ui.set_doc_meta(
        format!(
            "{} page{}",
            reader.page_count,
            if reader.page_count == 1 { "" } else { "s" }
        )
        .into(),
    );

    match state.render_state_pages(&reader) {
        Ok(images) => {
            ui.set_left_page(images.left);
            ui.set_right_page(images.right.unwrap_or_default());
        }
        Err(error) => {
            state.status = format!("Render error: {error}");
        }
    }

    if reader.cover_pages_from_pdf && reader.page_count > 0 {
        let front = reader.front_cover_page.unwrap_or(0);
        let back = reader
            .back_cover_page
            .unwrap_or_else(|| reader.page_count.saturating_sub(1));
        let front_image = state.page_image(front, 0).unwrap_or_default();
        let back_image = state.page_image(back, 0).unwrap_or_default();
        ui.set_front_cover_tint(cover_tint_from_image(&front_image).unwrap_or(DEFAULT_COVER_TINT));
        ui.set_back_cover_tint(cover_tint_from_image(&back_image).unwrap_or(DEFAULT_COVER_TINT));
        ui.set_front_cover_image(front_image);
        ui.set_back_cover_image(back_image);
    } else {
        ui.set_front_cover_image(Image::default());
        ui.set_back_cover_image(Image::default());
        ui.set_front_cover_tint(DEFAULT_COVER_TINT);
        ui.set_back_cover_tint(DEFAULT_COVER_TINT);
    }

    if let Some(handle) = state.handle {
        if reader.page_count > 0 {
            if reader.at_front_cover || reader.at_back_cover {
                // Synthetic covers keep the document's natural page shape;
                // per-page rotation only applies to interior pages.
                let aspect_page = if reader.at_back_cover {
                    reader.page_count.saturating_sub(1)
                } else {
                    0
                };
                if let Ok(page_info) = state.engine.page_info(handle, aspect_page) {
                    let aspect = page_info.aspect_ratio().clamp(0.05, 20.0);
                    ui.set_book_aspect(aspect);
                    ui.set_right_book_aspect(aspect);
                }
            } else if let Some(&first_page) = reader.visible_pages.first() {
                let first_rotation = reader.visible_page_rotations.first().copied().unwrap_or(0);
                let left_aspect = state
                    .engine
                    .page_info(handle, first_page)
                    .map(|info| {
                        info.aspect_ratio_with_extra_rotation(first_rotation)
                            .clamp(0.05, 20.0)
                    })
                    .unwrap_or(A4_ASPECT);
                let right_aspect = if reader.spread {
                    match (
                        reader.visible_pages.get(1).copied(),
                        reader.visible_page_rotations.get(1).copied(),
                    ) {
                        (Some(second_page), Some(second_rotation)) => state
                            .engine
                            .page_info(handle, second_page)
                            .map(|info| {
                                info.aspect_ratio_with_extra_rotation(second_rotation)
                                    .clamp(0.05, 20.0)
                            })
                            .unwrap_or(left_aspect),
                        // A lone last page leaves a blank page of the same
                        // shape as its neighbor inside the spread.
                        _ => left_aspect,
                    }
                } else {
                    left_aspect
                };
                ui.set_book_aspect(left_aspect);
                ui.set_right_book_aspect(right_aspect);
            }
        }
    }

    let count = reader.page_count.max(1);
    let page_label = if reader.at_front_cover {
        format!("Cover / {count}")
    } else if reader.at_back_cover {
        format!("Back / {count}")
    } else {
        match reader.visible_pages.as_slice() {
            [first, second] => format!("{}-{} / {count}", first + 1, second + 1),
            _ => format!("{} / {count}", reader.current_page + 1),
        }
    };
    ui.set_page_label(page_label.into());
    let page_input = if reader.at_front_cover {
        "1".to_string()
    } else if reader.at_back_cover {
        count.to_string()
    } else {
        (reader.current_page + 1).to_string()
    };
    ui.set_page_input(page_input.into());
    ui.set_can_prev(reader.can_prev);
    ui.set_can_next(reader.can_next);
    ui.set_doc_title(state.title.clone().into());
    ui.set_status_text(state.status.clone().into());
    ui.set_flipping(state.flip.is_some());
    ui.set_at_cover(reader.at_front_cover && state.flip.is_none());
    ui.set_at_back_cover(reader.at_back_cover && state.flip.is_none());
    ui.set_single_turn(false);
    ui.set_cover_opening(false);
    ui.set_cover_closing(false);
    ui.set_back_opening(false);
    ui.set_back_closing(false);

    if reader.at_front_cover {
        // Lifting the closed front cover previews the first interior page.
        let peek = if reader.cover_pages_from_pdf {
            if reader.page_count > 2 {
                let rotation = state.page_rotation(1);
                state.page_image(1, rotation).unwrap_or_default()
            } else {
                Image::default()
            }
        } else if reader.page_count > 0 {
            let rotation = state.page_rotation(0);
            state.page_image(0, rotation).unwrap_or_default()
        } else {
            Image::default()
        };
        ui.set_peek_next_right(peek);
        ui.set_peek_prev_left(Image::default());
        ui.set_peek_next_cover(false);
        ui.set_peek_prev_cover(false);
    } else if reader.at_back_cover {
        // Lifting the closed back cover previews the last interior page.
        let peek = if reader.cover_pages_from_pdf {
            if reader.page_count > 2 {
                let last_page = reader.page_count - 2;
                let rotation = state.page_rotation(last_page);
                state.page_image(last_page, rotation).unwrap_or_default()
            } else {
                Image::default()
            }
        } else if reader.page_count > 0 {
            let last_page = reader.page_count.saturating_sub(1);
            let rotation = state.page_rotation(last_page);
            state.page_image(last_page, rotation).unwrap_or_default()
        } else {
            Image::default()
        };
        ui.set_peek_prev_left(peek);
        ui.set_peek_next_right(Image::default());
        ui.set_peek_next_cover(false);
        ui.set_peek_prev_cover(false);
    } else {
        let (next, next_cover) = state.peek_target(true);
        let (prev, prev_cover) = state.peek_target(false);
        ui.set_peek_next_right(next);
        ui.set_peek_prev_left(prev);
        ui.set_peek_next_cover(next_cover);
        ui.set_peek_prev_cover(prev_cover);
    }

    if let Some(flip) = &state.flip {
        ui.set_flip_forward(flip.forward);
    }
    push_highlights(ui, state);
    push_text_overlays(ui, state);
    push_rotation_ui(ui, state);
    if keep_context_menu {
        let visible = visible_page_indices(state);
        let valid = state
            .context_menu
            .is_some_and(|context| visible.contains(&context.page_index));
        if valid {
            push_context_menu(ui, state);
        } else {
            close_context_menu(ui, state);
        }
    }
    save_reading_position(state);
}

fn title_from_path(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| "Untitled".to_string())
}

/// Open a document from any engine source.
///
/// Callers must not hold the `RefCell` borrow while showing a native file
/// dialog; pick the path first, then call this.
fn open_source(
    ui: &MainWindow,
    state: &mut AppState,
    source: DocumentSource,
    display: String,
    title_fallback: String,
    recent_path: Option<PathBuf>,
    document_key: Option<PathBuf>,
) {
    match state.engine.open(&source) {
        Ok(handle) => {
            if state.presentation_mode {
                set_presentation_mode(ui, state, false);
            }
            // Persist where the previous document was left before swapping.
            save_reading_position(state);
            if let Some(old) = state.handle.take() {
                let _ = state.engine.close(old);
            }
            state.handle = Some(handle);
            state.cache.clear();
            state.flip = None;
            state.pending_flip_steps = 0;
            state.page_texts.clear();
            state.selection = None;
            state.selection_drag = None;
            state.tool_mode = TextTool::Read;
            state.auto_tool = false;
            state.page_hovered = false;
            state.active_tool = None;
            state.comments_open = false;
            state.comment_editor = None;
            state.context_menu = None;
            state.drawing = None;
            state.selected_text_note = None;
            state.text_note_drag = None;
            state.undo_stack.clear();
            state.redo_stack.clear();
            state.text_editor = None;
            state.text_editor_can_delete = false;
            ui.set_print_open(false);
            ui.set_tool_page_open(false);
            ui.set_active_tool_index(-1);
            ui.set_comments_open(false);
            ui.set_comment_editor_open(false);
            ui.set_text_editor_open(false);
            ui.set_context_menu_open(false);
            state.document_key = document_key;
            state.highlights = state
                .document_key
                .as_ref()
                .map(|key| state.highlight_store.get(key))
                .unwrap_or_default();
            state.comments = state
                .document_key
                .as_ref()
                .map(|key| state.comment_store.get(key))
                .unwrap_or_default();
            state.bookmarks = state
                .document_key
                .as_ref()
                .map(|key| state.bookmark_store.pages_for(key))
                .unwrap_or_default();
            state.strokes = state
                .document_key
                .as_ref()
                .map(|key| state.stroke_store.get(key))
                .unwrap_or_default();
            state.text_notes = state
                .document_key
                .as_ref()
                .map(|key| state.text_note_store.get(key))
                .unwrap_or_default();
            state.next_comment_id = state
                .comments
                .iter()
                .map(|comment| comment.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            state.next_text_note_id = state
                .text_notes
                .iter()
                .map(|note| note.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            reset_search(ui, state);
            clear_toc_ui(ui, state);

            match state.engine.document_info(handle) {
                Ok(info) => {
                    let mut session = ReaderSession::new(info.page_count, viewport_from(ui));
                    session.dispatch(ReaderAction::SetPdfCoverPages(
                        state.preferences.cover_pages_from_pdf(),
                    ));
                    let restored = state
                        .document_key
                        .as_ref()
                        .and_then(|key| state.reading_positions.get(key));
                    if let Some(position) = restored {
                        restore_reading_position(&mut session, position);
                    }
                    let resumed = restored.and_then(|position| {
                        let reader = session.state();
                        if position.at_front_cover || reader.page_count == 0 {
                            None
                        } else if reader.at_back_cover {
                            Some("the back cover".to_string())
                        } else {
                            Some(format!("page {}", reader.current_page + 1))
                        }
                    });
                    state.session = Some(session);
                    let outline = state.engine.outline(handle).unwrap_or_default();
                    state.toc_entries.clear();
                    flatten_outline(&outline, 0, &mut state.toc_entries);
                    state.title = info
                        .title
                        .clone()
                        .filter(|title| !title.trim().is_empty())
                        .unwrap_or(title_fallback);
                    state.author = info
                        .author
                        .clone()
                        .filter(|author| !author.trim().is_empty())
                        .unwrap_or_default();
                    let toc = if info.outline_available {
                        " · outline available"
                    } else {
                        ""
                    };
                    state.status = format!("Opened {display} ({} pages{toc})", info.page_count);
                    if let Some(resumed) = resumed {
                        state.status.push_str(&format!(" · resumed at {resumed}"));
                    }
                    if let Some(path) = recent_path {
                        state.recent.add(path);
                        let _ = state.paths.ensure();
                        let _ = state.recent.save(&state.paths.recent_files_path());
                    }
                    refresh(ui, state);
                }
                Err(error) => {
                    state.status = format!("Could not read document: {error}");
                    state.session = None;
                    state.document_key = None;
                    state.highlights.clear();
                    state.comments.clear();
                    refresh(ui, state);
                }
            }
        }
        Err(error) => {
            state.status = format!("Could not open {display}: {error}");
            ui.set_status_text(state.status.clone().into());
        }
    }
}

fn document_key_for_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Open a document at `path`.
fn open_path(ui: &MainWindow, state: &mut AppState, path: PathBuf) {
    let display = path.display().to_string();
    let fallback = title_from_path(&path);
    let key = document_key_for_path(&path);
    open_source(
        ui,
        state,
        DocumentSource::Path(path.clone()),
        display,
        fallback,
        Some(path),
        Some(key),
    );
}

/// Open the bundled sample document.
fn open_demo(ui: &MainWindow, state: &mut AppState) {
    let source = DocumentSource::Bytes {
        name: Some("Pustaka Demo".to_string()),
        data: DEMO_PDF.to_vec(),
    };
    open_source(
        ui,
        state,
        source,
        "the built-in sample PDF".to_string(),
        "Pustaka Demo Document".to_string(),
        None,
        Some(PathBuf::from("builtin://pustaka-demo.pdf")),
    );
}

/// Close the current document and return to the welcome page.
fn close_document(ui: &MainWindow, state: &mut AppState) {
    save_reading_position(state);
    if let Some(handle) = state.handle.take() {
        let _ = state.engine.close(handle);
    }
    state.session = None;
    state.cache.clear();
    state.flip = None;
    state.pending_flip_steps = 0;
    state.document_key = None;
    state.page_texts.clear();
    state.highlights.clear();
    state.comments.clear();
    state.bookmarks.clear();
    state.strokes.clear();
    state.text_notes.clear();
    state.next_text_note_id = 1;
    state.selected_text_note = None;
    state.text_note_drag = None;
    state.undo_stack.clear();
    state.redo_stack.clear();
    state.drawing = None;
    state.text_editor = None;
    state.text_editor_can_delete = false;
    state.next_comment_id = 1;
    state.comment_editor = None;
    state.comments_open = false;
    clear_toc_ui(ui, state);
    state.context_menu = None;
    state.selection = None;
    state.selection_drag = None;
    state.tool_mode = TextTool::Read;
    state.auto_tool = false;
    state.page_hovered = false;
    if state.presentation_mode {
        state.presentation_mode = false;
        ui.set_presentation_mode(false);
        if !state.presentation_prev_fullscreen {
            ui.window().set_fullscreen(false);
            ui.set_is_fullscreen(false);
            state.last_fullscreen = false;
        }
        state.presentation_prev_fullscreen = false;
    }
    let reader = reader_tool_index();
    state.active_tool = Some(reader);
    ui.set_print_open(false);
    ui.set_tool_page_open(false);
    ui.set_active_tool_index(i32::try_from(reader).unwrap_or(0));
    ui.set_comments_open(false);
    ui.set_comment_editor_open(false);
    ui.set_text_editor_open(false);
    ui.set_context_menu_open(false);
    state.title = "Pustaka".to_string();
    state.author = String::new();
    state.status = "Open a PDF or choose a recent document to start reading.".to_string();
    reset_search(ui, state);
    refresh(ui, state);
}

/// Restore the remembered app window position and size before the window is
/// shown. Geometry is stored in physical screen pixels.
pub fn restore_window_geometry(ui: &MainWindow, state: &AppState) {
    let Some(geometry) = state.preferences.window_geometry() else {
        return;
    };
    let window = ui.window();
    window.set_size(slint::PhysicalSize::new(
        geometry.width.max(200),
        geometry.height.max(200),
    ));
    window.set_position(slint::PhysicalPosition::new(geometry.x, geometry.y));
}

/// Remember the app window position and size so the next launch reopens at
/// the same screen location. Skipped while fullscreen so exiting fullscreen
/// does not overwrite the windowed bounds.
pub fn persist_window_geometry(ui: &MainWindow, state: &mut AppState) {
    let window = ui.window();
    if window.is_fullscreen() {
        return;
    }
    let position = window.position();
    let size = window.size();
    if size.width < 200 || size.height < 200 {
        return;
    }
    let geometry = WindowGeometry {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    if state.preferences.window_geometry() == Some(geometry) {
        return;
    }
    state.preferences.set_window_geometry(Some(geometry));
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save window position: {error}");
        ui.set_status_text(state.status.clone().into());
    }
}

/// Persist user state when the app is exiting through any path.
pub fn persist_state(state: &mut AppState) {
    save_reading_position(state);
}

fn goto_page(ui: &MainWindow, state: &mut AppState, text: &str) {
    state.pending_flip_steps = 0;
    close_context_menu(ui, state);
    let Some(session) = state.session.as_mut() else {
        return;
    };

    let page_count = session.page_count();
    let trimmed = text.trim();
    let requested = if trimmed == "-1" {
        page_count.saturating_sub(1)
    } else {
        trimmed
            .parse::<u32>()
            .unwrap_or(1)
            .saturating_sub(1)
            .min(page_count.saturating_sub(1))
    };

    session.dispatch(ReaderAction::GoToPage(requested));
    refresh(ui, state);
}

fn flip_kind(old: &ReaderState, new: &ReaderState) -> FlipKind {
    if old.at_front_cover {
        return FlipKind::OpenCover;
    }
    if new.at_front_cover {
        return FlipKind::CloseCover;
    }
    if old.at_back_cover {
        return FlipKind::OpenBack;
    }
    if new.at_back_cover {
        return FlipKind::CloseBack;
    }
    // Content-to-content turns (including the final single page of an odd
    // page count) use the normal paper page-turn animation.
    FlipKind::Normal
}

fn flip_target(state: &ReaderState) -> FlipTarget {
    if state.at_front_cover {
        FlipTarget::FrontCover
    } else if state.at_back_cover {
        FlipTarget::BackCover
    } else {
        FlipTarget::Page(state.current_page)
    }
}

fn start_flip(ui: &MainWindow, state: &mut AppState, forward: bool) {
    close_context_menu(ui, state);
    if state.flip.is_some() {
        // Pipeline: queue the step instead of dropping the input. The
        // tick drains one queued step per completed flip, so holding an
        // arrow key or clicking edges repeatedly chains flips seamlessly.
        let delta = if forward { 1 } else { -1 };
        state.pending_flip_steps = (state.pending_flip_steps + delta).clamp(-8, 8);
        return;
    }

    let Some(session) = state.session.as_ref().cloned() else {
        return;
    };
    let reader = session.state();
    if forward && !reader.can_next {
        return;
    }
    if !forward && !reader.can_prev {
        return;
    }

    let mut target_session = session.clone();
    let target = target_session.dispatch(if forward {
        ReaderAction::NextPage
    } else {
        ReaderAction::PrevPage
    });
    if target.at_front_cover == reader.at_front_cover
        && target.at_back_cover == reader.at_back_cover
        && target.current_page == reader.current_page
        && target.visible_pages == reader.visible_pages
    {
        return;
    }

    let old = state.render_state_pages(&reader);
    let new = state.render_state_pages(&target);

    match (old, new) {
        (Ok(old), Ok(new)) => {
            let kind = flip_kind(&reader, &target);
            ui.set_old_left_page(old.left);
            ui.set_old_right_page(old.right.unwrap_or_default());
            ui.set_left_page(new.left);
            ui.set_right_page(new.right.unwrap_or_default());
            ui.set_flip_forward(forward);
            ui.set_flip_progress(0.0);
            ui.set_flipping(true);
            ui.set_single_turn(false);
            ui.set_cover_opening(kind == FlipKind::OpenCover);
            ui.set_cover_closing(kind == FlipKind::CloseCover);
            ui.set_back_opening(kind == FlipKind::OpenBack);
            ui.set_back_closing(kind == FlipKind::CloseBack);

            state.flip = Some(FlipState {
                target: flip_target(&target),
                forward,
                started: Instant::now(),
            });
            if state.preferences.sound_enabled() {
                state.sound.play();
            }
        }
        (Err(error), _) | (_, Err(error)) => {
            state.status = format!("Render error: {error}");
            ui.set_status_text(state.status.clone().into());
        }
    }
}

fn zoom_by(ui: &MainWindow, factor: f32) {
    let zoom = (ui.get_zoom() * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    ui.set_zoom(zoom);
}

/// List PDF files in a directory (name-sorted, capped) for the workspace.
fn list_workspace_pdfs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        })
        .collect();
    files.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    files.truncate(200);
    files
}

fn push_workspace_ui(ui: &MainWindow, state: &AppState) {
    let names: Vec<SharedString> = state
        .workspace_files
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string())
                .into()
        })
        .collect();
    ui.set_workspace_files(ModelRc::new(VecModel::from(names)));
    ui.set_workspace_folder(
        state
            .workspace_dir
            .as_ref()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_workspace_open(state.workspace_dir.is_some());
}

fn open_workspace_folder(ui: &MainWindow, state: &mut AppState) {
    // The folder dialog runs a nested event loop; the animation timer
    // skips ticks while state is borrowed (try_borrow_mut in tick).
    let Some(dir) = state.dialog.pick_folder() else {
        return;
    };
    state.workspace_files = list_workspace_pdfs(&dir);
    state.workspace_dir = Some(dir.clone());
    state
        .preferences
        .set_workspace_dir(Some(dir.display().to_string()));
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save workspace folder: {error}");
    } else {
        state.status = format!(
            "Workspace: {} PDF file{} in {}.",
            state.workspace_files.len(),
            if state.workspace_files.len() == 1 {
                ""
            } else {
                "s"
            },
            dir.display()
        );
    }
    ui.set_status_text(state.status.clone().into());
    push_workspace_ui(ui, state);
}

fn clear_workspace(ui: &MainWindow, state: &mut AppState) {
    state.workspace_dir = None;
    state.workspace_files.clear();
    state.preferences.set_workspace_dir(None);
    let _ = state.paths.ensure();
    let _ = state.preferences.save(&state.paths.preferences_path());
    push_workspace_ui(ui, state);
}

fn save_bookmarks(state: &mut AppState) {
    let Some(key) = state.document_key.clone() else {
        return;
    };
    state.bookmark_store.replace(&key, &state.bookmarks);
    let _ = state.paths.ensure();
    if let Err(error) = state.bookmark_store.save(&state.paths.bookmarks_path()) {
        state.status = format!("Could not save bookmarks: {error}");
    }
}

fn toggle_bookmark_page(ui: &MainWindow, state: &mut AppState, page: PageIndex) {
    if let Some(position) = state.bookmarks.iter().position(|&p| p == page) {
        state.bookmarks.remove(position);
        state.status = format!("Bookmark removed from page {}.", page + 1);
    } else {
        state.bookmarks.push(page);
        state.bookmarks.sort_unstable();
        state.status = format!("Bookmarked page {}.", page + 1);
    }
    save_bookmarks(state);
    ui.set_status_text(state.status.clone().into());
    push_text_overlays(ui, state);
}

fn toggle_bookmark_current(ui: &MainWindow, state: &mut AppState) {
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        state.status = "Open a PDF first, then bookmark a page.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    if reader.at_front_cover || reader.at_back_cover {
        state.status = "Covers can't be bookmarked — turn to a page first.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    }
    let page = reader.current_page;
    toggle_bookmark_page(ui, state, page);
}

fn context_toggle_bookmark(ui: &MainWindow, state: &mut AppState) {
    let Some(context) = state.context_menu else {
        return;
    };
    close_context_menu(ui, state);
    toggle_bookmark_page(ui, state, context.page_index);
}

fn copy_page_text(ui: &MainWindow, state: &mut AppState) {
    let Some((page, _)) = visible_page_for_side(state, 0) else {
        state.status = "Open a PDF first, then copy page text.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let Some(text) = state.ensure_page_text(page).cloned() else {
        state.status = "This page has no extractable text.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let full = text.selection_text(TextRange {
        start: 0,
        end: text.chars.len(),
    });
    if full.trim().is_empty() {
        state.status = format!("Page {} has no extractable text.", page + 1);
        ui.set_status_text(state.status.clone().into());
        return;
    }
    match state.clipboard.set_text(&full) {
        Ok(()) => {
            state.status = format!(
                "Copied all text from page {} ({} characters).",
                page + 1,
                full.chars().count()
            );
        }
        Err(error) => state.status = format!("Could not copy page text: {error}"),
    }
    ui.set_status_text(state.status.clone().into());
}

fn cut_selection(ui: &MainWindow, state: &mut AppState) {
    let Some(selection) = state
        .selection
        .filter(|selection| !selection.range.is_empty())
    else {
        state.status = "Select text first — PDF content itself is read-only, so Cut copies the selection and clears it.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    copy_selection(ui, state);
    if state
        .selection
        .filter(|s| !s.range.is_empty())
        .is_some_and(|s| s == selection)
    {
        state.selection = None;
        state.selection_drag = None;
        sync_auto_tool(ui, state);
        state.status = format!(
            "Cut {} characters (copied; PDF content unchanged).",
            selection.range.len()
        );
        ui.set_status_text(state.status.clone().into());
        push_text_overlays(ui, state);
    }
}

fn paste_pdf_path(ui: &MainWindow, state: &mut AppState) {
    // While the search box is focused, Ctrl/Cmd+V pastes clipboard text into
    // the query instead of treating it as a PDF path. The native menu bar can
    // consume the shortcut before Slint's text input sees it, so ask the
    // search field to paste at its current caret/selection.
    if state.search.open && ui.get_search_input_focused() {
        ui.set_search_paste_tick(ui.get_search_paste_tick().saturating_add(1));
        return;
    }
    let text = match state.clipboard.get_text() {
        Ok(text) => text.trim().to_string(),
        Err(error) => {
            state.status = format!("Could not read the clipboard: {error}");
            ui.set_status_text(state.status.clone().into());
            return;
        }
    };
    let candidate = PathBuf::from(&text);
    if text.to_lowercase().ends_with(".pdf") && candidate.is_file() {
        open_path(ui, state, candidate);
    } else {
        state.status =
            "Clipboard does not contain a path to a PDF file. Copy a PDF's file path first."
                .to_string();
        ui.set_status_text(state.status.clone().into());
    }
}

fn render_print_preview(ui: &MainWindow, state: &mut AppState, page: PageIndex, count: u32) {
    state.print_preview_page = page;
    let rotation = state.page_rotation(page);
    if let Ok(image) = state.page_image(page, rotation) {
        ui.set_print_preview(image);
    }
    ui.set_print_preview_page(i32::try_from(page + 1).unwrap_or(i32::MAX));
    ui.set_print_preview_label(format!("Page {} of {count}", page + 1).into());
}

fn open_print_dialog(ui: &MainWindow, state: &mut AppState) {
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        state.status = "Open a PDF first, then print.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    };
    let count = reader.page_count;
    if count == 0 {
        state.status = "This document has no printable pages.".to_string();
        ui.set_status_text(state.status.clone().into());
        return;
    }
    let current = reader.current_page.min(count - 1);
    ui.set_print_page_count(i32::try_from(count).unwrap_or(i32::MAX));
    ui.set_print_current_page(i32::try_from(current + 1).unwrap_or(i32::MAX));
    ui.set_print_range_mode(0);
    ui.set_print_range_from("1".into());
    ui.set_print_range_to(count.to_string().into());
    ui.set_print_error("".into());
    render_print_preview(ui, state, current, count);
    ui.set_print_open(true);
}

fn step_print_preview(ui: &MainWindow, state: &mut AppState, delta: i32) {
    if !ui.get_print_open() {
        return;
    }
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        return;
    };
    let count = reader.page_count;
    if count == 0 {
        return;
    }
    let last = count - 1;
    let current = state.print_preview_page.min(last);
    let next = if delta < 0 {
        current.saturating_sub(1)
    } else {
        (current + 1).min(last)
    };
    if next != state.print_preview_page {
        render_print_preview(ui, state, next, count);
    }
}

fn close_print_dialog(ui: &MainWindow, _state: &mut AppState) {
    ui.set_print_open(false);
    ui.set_print_error("".into());
}

fn prepare_print_path(state: &AppState) -> Result<PathBuf, String> {
    match state.document_key.clone() {
        Some(key) if key.is_file() => Ok(key),
        _ => {
            // Built-in sample (or otherwise path-less): print the embedded
            // demo bytes via a temp file.
            let temp = std::env::temp_dir().join("pustaka-demo-print.pdf");
            fs::write(&temp, DEMO_PDF)
                .map(|()| temp)
                .map_err(|error| format!("Could not prepare print file: {error}"))
        }
    }
}

fn confirm_print(ui: &MainWindow, state: &mut AppState) {
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        ui.set_print_error("Open a PDF first, then print.".into());
        return;
    };
    let count = reader.page_count;
    if count == 0 {
        ui.set_print_error("This document has no printable pages.".into());
        return;
    }
    let page_range = match ui.get_print_range_mode() {
        0 => None,
        1 => {
            let page = (reader.current_page + 1).clamp(1, count);
            Some((page, page))
        }
        2 => {
            let from_text = ui.get_print_range_from().to_string();
            let to_text = ui.get_print_range_to().to_string();
            let (Ok(first), Ok(last)) = (
                from_text.trim().parse::<u32>(),
                to_text.trim().parse::<u32>(),
            ) else {
                ui.set_print_error("Enter page numbers for the custom range.".into());
                return;
            };
            if first == 0 || last < first || last > count {
                ui.set_print_error(format!("Enter a range between 1 and {count}.").into());
                return;
            }
            Some((first, last))
        }
        _ => None,
    };
    let path = match prepare_print_path(state) {
        Ok(path) => path,
        Err(error) => {
            ui.set_print_error(error.clone().into());
            state.status = error;
            ui.set_status_text(state.status.clone().into());
            return;
        }
    };
    match print_pdf_file_with_options(&path, PrintOptions { page_range }) {
        Ok(message) => {
            state.status = message;
            ui.set_status_text(state.status.clone().into());
            ui.set_print_open(false);
            ui.set_print_error("".into());
        }
        Err(error) => {
            ui.set_print_error(error.clone().into());
            state.status = error;
            ui.set_status_text(state.status.clone().into());
        }
    }
}

fn toggle_tools_pane(ui: &MainWindow, state: &mut AppState) {
    let compact = !state.preferences.tools_pane_compact();
    state.preferences.set_tools_pane_compact(compact);
    ui.set_tools_pane_compact(compact);
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save settings: {error}");
        ui.set_status_text(state.status.clone().into());
    }
}

fn set_flip_fast_pref(ui: &MainWindow, state: &mut AppState, fast: bool) {
    state.preferences.set_flip_fast(fast);
    ui.set_flip_fast(fast);
    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save settings: {error}");
        ui.set_status_text(state.status.clone().into());
    }
}

fn toggle_sound(ui: &MainWindow, state: &mut AppState) {
    let enabled = !state.preferences.sound_enabled();
    state.preferences.set_sound_enabled(enabled);
    ui.set_sound_enabled(enabled);

    let _ = state.paths.ensure();
    if let Err(error) = state.preferences.save(&state.paths.preferences_path()) {
        state.status = format!("Could not save settings: {error}");
        ui.set_status_text(state.status.clone().into());
    }
}

fn toggle_fullscreen(ui: &MainWindow) {
    let window = ui.window();
    let target = !window.is_fullscreen();
    window.set_fullscreen(target);
    ui.set_is_fullscreen(target);
}

fn exit_fullscreen(ui: &MainWindow) {
    let window = ui.window();
    window.set_fullscreen(false);
    ui.set_is_fullscreen(false);
}

fn ease_in_out(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Called from the shared timer: advances flips and tracks viewport changes.
pub fn tick(ui: &MainWindow, state: &mut AppState) {
    let fullscreen = ui.window().is_fullscreen();
    if fullscreen != state.last_fullscreen {
        state.last_fullscreen = fullscreen;
        ui.set_is_fullscreen(fullscreen);
    }

    let viewport = viewport_from(ui);
    if (viewport.width_px - state.last_viewport.width_px).abs() > 1.0
        || (viewport.height_px - state.last_viewport.height_px).abs() > 1.0
    {
        state.last_viewport = viewport;
        if let Some(session) = state.session.as_mut() {
            session.dispatch(ReaderAction::SetViewport(viewport));
        }
        if state.flip.is_none() {
            refresh(ui, state);
        }
    }

    let Some(flip) = state.flip.as_ref() else {
        return;
    };

    let flip_duration = if state.preferences.flip_fast() {
        FLIP_FAST_DURATION
    } else {
        FLIP_DURATION
    };
    let raw = (flip.started.elapsed().as_secs_f32() / flip_duration.as_secs_f32()).clamp(0.0, 1.0);
    ui.set_flip_progress(ease_in_out(raw));

    if raw >= 1.0 {
        let target = flip.target;
        ui.set_flip_progress(1.0);
        state.flip = None;
        ui.set_flipping(false);

        if let Some(session) = state.session.as_mut() {
            let page_count = session.page_count();
            match target {
                FlipTarget::FrontCover => {
                    if page_count > 0 {
                        session.dispatch(ReaderAction::GoToPage(0));
                        session.dispatch(ReaderAction::PrevPage);
                    }
                }
                FlipTarget::BackCover => {
                    if page_count > 0 {
                        session.dispatch(ReaderAction::GoToPage(page_count - 1));
                        session.dispatch(ReaderAction::NextPage);
                    }
                }
                FlipTarget::Page(page) => {
                    session.dispatch(ReaderAction::GoToPage(page));
                }
            }
        }
        refresh(ui, state);

        // Pipeline: immediately start the next queued flip (if any) so
        // rapid navigation has no dead time between animations.
        if state.pending_flip_steps != 0 {
            let forward = state.pending_flip_steps > 0;
            state.pending_flip_steps -= if forward { 1 } else { -1 };
            start_flip(ui, state, forward);
            if state.flip.is_none() {
                // Boundary reached (e.g. queued past the last page).
                state.pending_flip_steps = 0;
            }
        }
    }
}

/// Rotate one explicitly chosen visible page (`side` 0 = left/current page,
/// 1 = right page of a spread) clockwise or counter-clockwise by 90° and
/// return a user-facing status message. Other pages keep their orientation.
fn rotate_session_page(session: &mut ReaderSession, side: usize, clockwise: bool) -> String {
    let reader = session.state();
    if reader.at_front_cover || reader.at_back_cover || reader.visible_pages.is_empty() {
        return "Open the book to rotate a page.".to_string();
    }
    let page = if side == 1 {
        match reader.visible_pages.get(1) {
            Some(&page) => page,
            None => return "There is no right page in this view.".to_string(),
        }
    } else {
        reader.visible_pages[0]
    };
    session.dispatch(ReaderAction::RotatePage {
        page_index: page,
        clockwise,
    });
    let rotation = session.page_rotation(page);
    let direction = if clockwise {
        "clockwise"
    } else {
        "counter-clockwise"
    };
    format!("Rotated page {} {direction} ({rotation}°)", page + 1)
}

/// Rotate one target page in the active session. `side` picks the left or
/// right page explicitly; rotation is stored per page in the session so each
/// page keeps its own orientation as the reader navigates.
fn rotate_page(ui: &MainWindow, state: &mut AppState, side: usize, clockwise: bool) {
    if state.flip.is_some() {
        return;
    }
    let Some(session) = state.session.as_mut() else {
        return;
    };
    state.status = rotate_session_page(session, side, clockwise);
    refresh(ui, state);
}

/// Connect Slint callbacks to app logic.
pub fn wire(ui: &MainWindow, state: Rc<RefCell<AppState>>) {
    let weak = ui.as_weak();
    push_tools(ui);
    // The reader is the default welcome page, so its tool tile starts selected.
    let reader = reader_tool_index();
    ui.set_active_tool_index(i32::try_from(reader).unwrap_or(0));
    if let Ok(mut state) = state.try_borrow_mut() {
        state.active_tool = Some(reader);
    }

    // Slint's DropArea only handles drags started inside the window, so
    // listen to winit's OS file-drop events for files dragged in from the
    // desktop/file manager.
    {
        let drop_state = state.clone();
        let drop_weak = weak.clone();
        ui.window()
            .on_winit_window_event(move |_, event| match event {
                winit::event::WindowEvent::HoveredFile(_) => {
                    if let Some(ui) = drop_weak.upgrade() {
                        ui.set_drag_hover(true);
                    }
                    EventResult::Propagate
                }
                winit::event::WindowEvent::HoveredFileCancelled => {
                    if let Some(ui) = drop_weak.upgrade() {
                        ui.set_drag_hover(false);
                    }
                    EventResult::Propagate
                }
                winit::event::WindowEvent::DroppedFile(path) => {
                    if let Some(ui) = drop_weak.upgrade() {
                        ui.set_drag_hover(false);
                        if let Ok(mut state) = drop_state.try_borrow_mut() {
                            if path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                            {
                                open_path(&ui, &mut state, path.clone());
                            } else {
                                state.status =
                                    "Only PDF files can be opened by dropping.".to_string();
                                ui.set_status_text(state.status.clone().into());
                            }
                        }
                    }
                    EventResult::PreventDefault
                }
                _ => EventResult::Propagate,
            });
    }

    ui.on_open_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };

            // Do not hold the RefCell borrow while the native dialog runs its
            // nested event loop (the animation timer also needs the state).
            let dialog = { state.borrow().dialog };
            let Some(path) = dialog.pick_pdf() else {
                return;
            };

            if let Ok(mut state) = state.try_borrow_mut() {
                open_path(&ui, &mut state, path);
            }
        }
    });

    ui.on_next_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    start_flip(&ui, &mut state, true);
                }
            }
        }
    });

    ui.on_prev_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    start_flip(&ui, &mut state, false);
                }
            }
        }
    });

    ui.on_goto_page({
        let state = state.clone();
        let weak = weak.clone();
        move |text| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    goto_page(&ui, &mut state, text.as_str());
                }
            }
        }
    });

    ui.on_zoom_in({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                zoom_by(&ui, 1.1);
            }
        }
    });

    ui.on_zoom_out({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                zoom_by(&ui, 1.0 / 1.1);
            }
        }
    });

    ui.on_zoom_reset({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_zoom(1.0);
            }
        }
    });

    ui.on_rotate_left({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    rotate_page(&ui, &mut state, 0, false);
                }
            }
        }
    });

    ui.on_rotate_right({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    rotate_page(&ui, &mut state, 0, true);
                }
            }
        }
    });

    ui.on_toggle_fullscreen({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                toggle_fullscreen(&ui);
            }
        }
    });

    ui.on_toggle_sound({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_sound(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toggle_tools_pane({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_tools_pane(&ui, &mut state);
                }
            }
        }
    });

    ui.on_set_flip_fast({
        let state = state.clone();
        let weak = weak.clone();
        move |fast| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_flip_fast_pref(&ui, &mut state, fast);
                }
            }
        }
    });

    ui.on_toggle_bookmark({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_bookmark_current(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_toggle_bookmark({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_toggle_bookmark(&ui, &mut state);
                }
            }
        }
    });

    ui.on_copy_page_text({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    copy_page_text(&ui, &mut state);
                }
            }
        }
    });

    ui.on_cut_selection({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    cut_selection(&ui, &mut state);
                }
            }
        }
    });

    ui.on_paste_pdf_path({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    paste_pdf_path(&ui, &mut state);
                }
            }
        }
    });

    ui.on_print_document({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_print_dialog(&ui, &mut state);
                }
            }
        }
    });

    ui.on_print_preview_step({
        let state = state.clone();
        let weak = weak.clone();
        move |delta| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    step_print_preview(&ui, &mut state, delta);
                }
            }
        }
    });

    ui.on_print_confirm({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    confirm_print(&ui, &mut state);
                }
            }
        }
    });

    ui.on_print_dialog_close({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_print_dialog(&ui, &mut state);
                }
            }
        }
    });

    ui.on_open_workspace_folder({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_workspace_folder(&ui, &mut state);
                }
            }
        }
    });

    ui.on_clear_workspace({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_workspace(&ui, &mut state);
                }
            }
        }
    });

    ui.on_open_workspace_file({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        if let Some(path) = state.workspace_files.get(index).cloned() {
                            open_path(&ui, &mut state, path);
                        }
                    }
                }
            }
        }
    });

    ui.on_escape_pressed({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                exit_fullscreen(&ui);
            }
        }
    });

    ui.on_home_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_document(&ui, &mut state);
                }
            }
        }
    });

    ui.on_open_recent({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            let Some(ui) = weak.upgrade() else { return };
            let target = {
                let Ok(state) = state.try_borrow() else {
                    return;
                };
                state
                    .welcome_targets
                    .get(usize::try_from(index).unwrap_or(usize::MAX))
                    .cloned()
            };
            let Some(target) = target else { return };
            if let Ok(mut state) = state.try_borrow_mut() {
                match target {
                    WelcomeTarget::Demo => open_demo(&ui, &mut state),
                    WelcomeTarget::Path(path) => open_path(&ui, &mut state, path),
                }
            }
        }
    });

    ui.on_search_open_requested({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_search(&ui, &mut state);
                }
            }
        }
    });

    ui.on_search_close({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_search(&ui, &mut state);
                }
            }
        }
    });

    ui.on_search_query_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |query| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    state.search.query = query.to_string();
                    state.search.active_visited = false;
                    run_search(&ui, &mut state);
                    push_search_ui(&ui, &state);
                }
            }
        }
    });

    ui.on_search_match_case_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |enabled| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    state.search.options.match_case = enabled;
                    state.search.active_visited = false;
                    run_search(&ui, &mut state);
                    push_search_ui(&ui, &state);
                }
            }
        }
    });

    ui.on_search_whole_word_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |enabled| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    state.search.options.match_whole_word = enabled;
                    state.search.active_visited = false;
                    run_search(&ui, &mut state);
                    push_search_ui(&ui, &state);
                }
            }
        }
    });

    ui.on_search_next({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    step_search(&ui, &mut state, true);
                }
            }
        }
    });

    ui.on_search_prev({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    step_search(&ui, &mut state, false);
                }
            }
        }
    });

    ui.on_search_result_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        focus_search_match(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_rotate_page({
        let state = state.clone();
        let weak = weak.clone();
        move |side, clockwise| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    rotate_page(
                        &ui,
                        &mut state,
                        usize::try_from(side).unwrap_or(0),
                        clockwise,
                    );
                }
            }
        }
    });

    ui.on_set_tool({
        let state = state.clone();
        let weak = weak.clone();
        move |tool| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    // An explicit choice ends any hover-driven selection.
                    state.auto_tool = false;
                    set_tool(&ui, &mut state, tool);
                }
            }
        }
    });

    // While no tool is armed, hovering the page block arms the Select tool,
    // and leaving it disarms it again. Explicitly chosen tools are untouched.
    ui.on_page_hover_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |inside| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    // The open context menu overlay sits above the page, so
                    // hovering it makes every page surface report hover=false.
                    // Ignore that while the menu is open (its own close handler
                    // resynchronizes the hover-armed tool afterwards).
                    if state.context_menu.is_some() && !inside {
                        return;
                    }
                    state.page_hovered = inside;
                    if inside {
                        if state.tool_mode == TextTool::Read
                            && !state.auto_tool
                            && !state.presentation_mode
                        {
                            state.auto_tool = true;
                            set_tool(&ui, &mut state, 1);
                        }
                    } else if state.auto_tool
                        && !has_active_selection(&state)
                        && state.context_menu.is_none()
                    {
                        // Leaving the page disarms the hover-armed Select
                        // tool, except while a selection is alive so the
                        // pointer can reach the floating Copy/Highlight bar.
                        state.auto_tool = false;
                        set_tool(&ui, &mut state, 0);
                    }
                }
            }
        }
    });

    ui.on_highlight_color_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |kind| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_highlight_color(&ui, &mut state, kind);
                }
            }
        }
    });

    ui.on_selection_begin({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    selection_begin(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_selection_update({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    selection_update(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_selection_end({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    selection_end(&ui, &mut state);
                }
            }
        }
    });

    ui.on_copy_selection({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    copy_selection(&ui, &mut state);
                }
            }
        }
    });

    ui.on_highlight_selection({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    highlight_selection(&ui, &mut state);
                }
            }
        }
    });

    ui.on_clear_selection({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_selection(&ui, &mut state);
                }
            }
        }
    });

    ui.on_clear_all_highlights({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_all_highlights(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_open({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y, menu_x, menu_y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_context_menu(
                        &ui,
                        &mut state,
                        usize::try_from(side).unwrap_or(0),
                        x,
                        y,
                        menu_x,
                        menu_y,
                    );
                }
            }
        }
    });

    ui.on_context_close({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_context_menu(&ui, &mut state);
                    sync_auto_tool(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_copy_selection({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_copy_selection(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_rotate({
        let state = state.clone();
        let weak = weak.clone();
        move |clockwise| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_rotate(&ui, &mut state, clockwise);
                }
            }
        }
    });

    ui.on_context_color({
        let state = state.clone();
        let weak = weak.clone();
        move |kind| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_apply_color(&ui, &mut state, kind);
                }
            }
        }
    });

    ui.on_context_remove_highlight({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_remove_highlight(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_clear_page_highlights({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_clear_page_highlights(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_clear_all_highlights({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_all_highlights(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_add_comment({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_add_comment(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_edit_comment({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_edit_comment(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_delete_comment({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_delete_comment(&ui, &mut state);
                }
            }
        }
    });

    ui.on_comment_place({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    place_comment(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_comment_pin_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        open_existing_comment_editor(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_comments_toggle({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_comments_panel(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toc_toggle({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_toc_drawer(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toc_close({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_toc_drawer(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toc_tab_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |tab| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_toc_tab(&ui, &mut state, tab);
                }
            }
        }
    });

    ui.on_toc_entry_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        toc_entry_clicked(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_page_entry_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |page| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(page) = usize::try_from(page) {
                        page_entry_clicked(&ui, &mut state, page);
                    }
                }
            }
        }
    });

    ui.on_link_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |side, index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let (Ok(side), Ok(index)) = (usize::try_from(side), usize::try_from(index)) {
                        link_clicked(&ui, &mut state, side, index);
                    }
                }
            }
        }
    });

    ui.on_comment_edit({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        open_existing_comment_editor(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_comment_delete({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        delete_comment(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_comment_go({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        go_to_comment(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_comment_editor_save({
        let state = state.clone();
        let weak = weak.clone();
        move |text| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    save_comment_editor(&ui, &mut state, text.as_str());
                }
            }
        }
    });

    ui.on_comment_editor_cancel({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    cancel_comment_editor(&ui, &mut state);
                }
            }
        }
    });

    ui.on_tool_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_tool_placeholder(&ui, &mut state, index);
                }
            }
        }
    });

    ui.on_tool_menu_clicked({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_tool_from_menu(&ui, &mut state, index);
                }
            }
        }
    });

    ui.on_set_sound_volume({
        let state = state.clone();
        let weak = weak.clone();
        move |percent| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_sound_volume(&ui, &mut state, percent);
                }
            }
        }
    });

    // Pure check used by DropArea::can-drop while a drag hovers: accept
    // only drops carrying at least one .pdf file path.
    ui.on_drop_can_accept(|transfer| {
        transfer.file_paths().is_ok_and(|paths| {
            paths.into_iter().any(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            })
        })
    });

    ui.on_drop_files({
        let state = state.clone();
        let weak = weak.clone();
        move |transfer| {
            let path = transfer
                .file_paths()
                .ok()
                .and_then(|mut paths| {
                    paths.find(|path| {
                        path.extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                    })
                })
                .map(Path::to_path_buf);
            let Some(path) = path else {
                return;
            };
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_path(&ui, &mut state, path);
                }
            }
        }
    });

    ui.on_tool_page_close({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    close_tool_placeholder(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toggle_pdf_covers({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_pdf_covers(&ui, &mut state);
                }
            }
        }
    });

    ui.on_copy_page_image({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    copy_page_image(&ui, &mut state, None);
                }
            }
        }
    });

    ui.on_export_page_image({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                begin_export_page_image(&ui, &state, None, false);
            }
        }
    });

    ui.on_context_copy_page_image({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_copy_page_image(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_export_page_image({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                begin_export_page_image(&ui, &state, None, true);
            }
        }
    });

    ui.on_context_add_text({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_add_text(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_edit_text_note({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_edit_text_note(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_delete_text_note({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_delete_text_note(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_clear_page_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_clear_page_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_context_clear_all_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    context_clear_all_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_drawing_begin({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    drawing_begin(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_drawing_update({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    drawing_update(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_drawing_end({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    drawing_end(&ui, &mut state);
                }
            }
        }
    });

    ui.on_ink_color_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |kind| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_ink_color(&ui, &mut state, kind);
                }
            }
        }
    });

    ui.on_ink_width_changed({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    set_ink_width(&ui, &mut state, index);
                }
            }
        }
    });

    ui.on_clear_page_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_page_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_clear_all_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    clear_all_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_text_place({
        let state = state.clone();
        let weak = weak.clone();
        move |side, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    place_text(&ui, &mut state, usize::try_from(side).unwrap_or(0), x, y);
                }
            }
        }
    });

    ui.on_text_note_edit({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        open_existing_text_editor(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_text_note_delete({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if let Ok(index) = usize::try_from(index) {
                        delete_text_note_at(&ui, &mut state, index);
                    }
                }
            }
        }
    });

    ui.on_text_note_select({
        let state = state.clone();
        let weak = weak.clone();
        move |index| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    select_text_note(&ui, &mut state, index);
                }
            }
        }
    });

    ui.on_text_note_drag({
        let state = state.clone();
        let weak = weak.clone();
        move |index, x, y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    drag_text_note(&ui, &mut state, index, x, y);
                }
            }
        }
    });

    ui.on_text_note_drag_end({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    end_text_note_drag(&ui, &mut state);
                }
            }
        }
    });

    ui.on_text_note_context({
        let state = state.clone();
        let weak = weak.clone();
        move |index, abs_x, abs_y| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    open_text_note_context(&ui, &mut state, index, abs_x, abs_y);
                }
            }
        }
    });

    ui.on_text_editor_save({
        let state = state.clone();
        let weak = weak.clone();
        move |text| {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    save_text_editor(&ui, &mut state, text.as_str());
                }
            }
        }
    });

    ui.on_text_editor_cancel({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    cancel_text_editor(&ui, &mut state);
                }
            }
        }
    });

    ui.on_text_editor_delete({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    delete_text_editor_target(&ui, &mut state);
                }
            }
        }
    });

    ui.on_undo_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    undo_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_redo_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    redo_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toggle_presentation({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_presentation(&ui, &mut state);
                }
            }
        }
    });

    ui.on_toggle_presentation_annotations({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    toggle_presentation_annotations(&ui, &mut state);
                }
            }
        }
    });

    ui.on_quit_app({
        let state = state.clone();
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                if let Ok(mut state) = state.try_borrow_mut() {
                    persist_window_geometry(&ui, &mut state);
                    persist_state(&mut state);
                }
            }
            let _ = slint::quit_event_loop();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use pustaka_contract::{NormalizedRect, PageTextChar};

    fn spread_session(page_count: u32) -> ReaderSession {
        ReaderSession::new(
            page_count,
            Viewport {
                width_px: 1200.0,
                height_px: 800.0,
            },
        )
    }

    #[test]
    fn rotating_explicit_page_leaves_neighbor_unchanged_and_wraps() {
        let mut session = spread_session(5);
        session.dispatch(ReaderAction::NextPage);
        assert_eq!(session.state().visible_pages, vec![0, 1]);

        let left = rotate_session_page(&mut session, 0, true);
        assert_eq!(left, "Rotated page 1 clockwise (90°)");
        assert_eq!(session.state().visible_page_rotations, vec![90, 0]);

        let right = rotate_session_page(&mut session, 1, true);
        assert_eq!(right, "Rotated page 2 clockwise (90°)");
        assert_eq!(session.state().visible_page_rotations, vec![90, 90]);

        let left_back = rotate_session_page(&mut session, 0, false);
        assert_eq!(left_back, "Rotated page 1 counter-clockwise (0°)");
        assert_eq!(session.state().visible_page_rotations, vec![0, 90]);
    }

    #[test]
    fn rotating_right_side_without_right_page_is_rejected() {
        let mut session = spread_session(5);
        for _ in 0..3 {
            session.dispatch(ReaderAction::NextPage);
        }
        assert_eq!(session.state().visible_pages, vec![4]);

        let message = rotate_session_page(&mut session, 1, true);
        assert_eq!(message, "There is no right page in this view.");
        assert_eq!(session.page_rotation(4), 0);
    }

    #[test]
    fn restore_saved_position_opens_page_and_back_cover() {
        let mut session = spread_session(6);
        assert!(session.state().at_front_cover);
        restore_reading_position(&mut session, ReadingPosition::on_page(3));
        assert_eq!(session.state().visible_pages, vec![2, 3]);

        let mut back = spread_session(6);
        restore_reading_position(&mut back, ReadingPosition::back_cover(5));
        assert!(back.state().at_back_cover);
        assert_eq!(back.state().current_page, 5);

        let mut front = spread_session(6);
        restore_reading_position(&mut front, ReadingPosition::front_cover());
        assert!(front.state().at_front_cover);
    }

    #[test]
    fn tool_catalog_has_ready_reader_and_placeholder_tools() {
        let ready = TOOL_CATALOG.iter().filter(|tool| tool.ready).count();
        assert_eq!(ready, 1);
        assert!(TOOL_CATALOG[0].ready);
        assert!(TOOL_CATALOG.len() >= 15);
        for tool in TOOL_CATALOG {
            assert!(!tool.title.trim().is_empty());
            assert!(!tool.description.trim().is_empty());
            assert!(!tool.category.trim().is_empty());
            assert!(!tool.features.is_empty());
            assert!(!tool.icon.trim().is_empty());
        }
        for pair in TOOL_CATALOG.windows(2) {
            assert_ne!(pair[0].title, pair[1].title);
        }
        for expected in [
            "Split PDF",
            "Merge PDF",
            "Compress PDF",
            "Export PDF",
            "Import PDF",
            "OCR / Scan",
            "Organize Pages",
            "Add Watermark",
        ] {
            let tool = TOOL_CATALOG
                .iter()
                .find(|tool| tool.title == expected)
                .unwrap_or_else(|| panic!("missing tool template: {expected}"));
            assert!(!tool.ready, "{expected} should stay a template placeholder");
        }
    }

    #[test]
    fn highlight_upsert_recolors_same_range_in_place() {
        let mut highlights = Vec::new();
        let range = TextRange::new(4, 12);
        assert!(!upsert_highlight_in(
            &mut highlights,
            2,
            range,
            HighlightColor::Yellow
        ));
        assert_eq!(highlights.len(), 1);

        assert!(upsert_highlight_in(
            &mut highlights,
            2,
            range,
            HighlightColor::Green
        ));
        assert_eq!(highlights.len(), 1);
        assert_eq!(highlights[0].color, HighlightColor::Green);

        // Same character range on another page is a distinct highlight.
        assert!(!upsert_highlight_in(
            &mut highlights,
            3,
            range,
            HighlightColor::Pink
        ));
        // Different range on the same page is also distinct.
        assert!(!upsert_highlight_in(
            &mut highlights,
            2,
            TextRange::new(12, 20),
            HighlightColor::Pink
        ));
        assert_eq!(highlights.len(), 3);
    }

    #[test]
    fn clear_page_highlights_only_removes_that_page() {
        let mut highlights = vec![
            TextHighlight {
                page_index: 0,
                range: TextRange::new(0, 4),
                color: HighlightColor::Yellow,
            },
            TextHighlight {
                page_index: 1,
                range: TextRange::new(0, 4),
                color: HighlightColor::Green,
            },
            TextHighlight {
                page_index: 1,
                range: TextRange::new(6, 10),
                color: HighlightColor::Pink,
            },
        ];
        assert_eq!(remove_page_highlights(&mut highlights, 1), 2);
        assert_eq!(highlights.len(), 1);
        assert_eq!(highlights[0].page_index, 0);
        assert_eq!(remove_page_highlights(&mut highlights, 1), 0);
    }

    #[test]
    fn comment_preview_uses_first_nonempty_line_and_ellipsizes() {
        assert_eq!(comment_preview("First line\nSecond line"), "First line");
        let long = "x".repeat(60);
        let preview = comment_preview(&long);
        assert!(preview.ends_with('…'));
        assert_eq!(preview.chars().count(), 49);
        assert_eq!(comment_preview("Short note"), "Short note");
    }

    #[test]
    fn highlight_kind_round_trips_colors() {
        for color in [
            HighlightColor::Yellow,
            HighlightColor::Green,
            HighlightColor::Pink,
        ] {
            assert_eq!(highlight_color_from_kind(highlight_kind(color)), color);
        }
    }

    #[test]
    fn unrotate_point_round_trips_clockwise_rotations() {
        let point = (0.23f32, 0.71f32);
        for rotation in [0u16, 90, 180, 270] {
            let rect = NormalizedRect {
                x: point.0,
                y: point.1,
                width: 0.0,
                height: 0.0,
            };
            let rotated = rect.rotated_clockwise(rotation);
            let back = unrotate_point(rotation, rotated.x, rotated.y);
            assert!(
                (back.0 - point.0).abs() < 1e-6,
                "x for {rotation}°: {back:?}"
            );
            assert!(
                (back.1 - point.1).abs() < 1e-6,
                "y for {rotation}°: {back:?}"
            );
        }
    }

    #[test]
    fn page_cache_keeps_rotation_variants_separate() {
        let mut cache = PageCache::default();
        cache.insert(3, 0, Image::default(), 16);
        assert!(cache.get(3, 0).is_some());
        assert!(cache.get(3, 90).is_none());

        cache.insert(3, 90, Image::default(), 16);
        assert!(cache.get(3, 0).is_some());
        assert!(cache.get(3, 90).is_some());
        assert_eq!(cache.bytes, 32);
    }

    #[test]
    fn render_dimensions_follow_total_rotation() {
        let portrait = PageInfo {
            width_pt: 595.0,
            height_pt: 842.0,
            rotation: 0,
        };
        let normal = render_dimensions(&portrait, 0);
        let rotated = render_dimensions(&portrait, 90);
        assert!(normal.0 < normal.1);
        assert_eq!(rotated, (normal.1, normal.0));

        let intrinsically_rotated = PageInfo {
            rotation: 90,
            ..portrait
        };
        assert_eq!(render_dimensions(&intrinsically_rotated, 0), rotated);
        assert_eq!(render_dimensions(&intrinsically_rotated, 90), normal);
    }

    #[test]
    fn content_margins_follow_text_bounds_and_rotation() {
        let text = PageText {
            chars: vec![
                PageTextChar {
                    ch: 'A',
                    rect: NormalizedRect {
                        x: 0.2,
                        y: 0.1,
                        width: 0.6,
                        height: 0.8,
                    },
                },
                // Zero-area control chars must not affect content bounds.
                PageTextChar {
                    ch: '\n',
                    rect: NormalizedRect {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    },
                },
            ],
        };
        let margins = content_margins_for_text(&text, 0).expect("text bounds");
        assert!((margins.left - 0.2).abs() < 1e-6);
        assert!((margins.right - 0.2).abs() < 1e-6);
        assert!((margins.top - 0.1).abs() < 1e-6);
        assert!((margins.bottom - 0.1).abs() < 1e-6);

        let rotated = content_margins_for_text(&text, 90).expect("rotated bounds");
        assert!((rotated.left - 0.1).abs() < 1e-6);
        assert!((rotated.right - 0.1).abs() < 1e-6);
        assert!((rotated.top - 0.2).abs() < 1e-6);
        assert!((rotated.bottom - 0.2).abs() < 1e-6);

        assert_eq!(content_margins_for_text(&PageText::default(), 0), None);
    }

    #[test]
    fn cover_tint_samples_border_and_ignores_center_content() {
        let (width, height) = (16u32, 24u32);
        let border = [220u8, 30, 40, 255];
        let center = [255u8, 255, 255, 255];
        let mut pixels = vec![center; (width * height) as usize];
        for y in 0..height {
            for x in 0..width {
                if x < 2 || x >= width - 2 || y < 2 || y >= height - 2 {
                    pixels[(y * width + x) as usize] = border;
                }
            }
        }
        let pixels: Vec<u8> = pixels.into_iter().flatten().collect();
        let image = Image::from_rgba8(SharedPixelBuffer::clone_from_slice(&pixels, width, height));
        assert_eq!(
            cover_tint_from_image(&image),
            Some(Color::from_rgb_u8(220, 30, 40))
        );
        assert_eq!(cover_tint_from_image(&Image::default()), None);
    }

    #[test]
    fn rotating_last_single_page_reports_one_page_and_ignores_cover() {
        let mut session = spread_session(5);
        for _ in 0..3 {
            session.dispatch(ReaderAction::NextPage);
        }
        assert_eq!(session.state().visible_pages, vec![4]);

        let message = rotate_session_page(&mut session, 0, true);
        assert_eq!(message, "Rotated page 5 clockwise (90°)");
        assert_eq!(session.page_rotation(4), 90);
        assert_eq!(session.page_rotation(0), 0);

        session.dispatch(ReaderAction::NextPage);
        assert!(session.state().at_back_cover);
        let cover = rotate_session_page(&mut session, 0, true);
        assert_eq!(cover, "Open the book to rotate a page.");
        assert_eq!(session.page_rotation(4), 90);
    }
}
