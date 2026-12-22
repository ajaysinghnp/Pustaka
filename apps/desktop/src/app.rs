//! Desktop shell wiring: engine + session + Slint UI.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pustaka_contract::{
    DocumentEngine, DocumentHandle, DocumentSource, PageIndex, PageInfo, PustakaError,
    ReaderAction, ReaderState, RenderRequest, RenderedPage, SearchMatch, SearchOptions, Viewport,
    A4_ASPECT,
};
use pustaka_engine::{PdfiumBackend, PustakaEngine, ReaderSession};
use pustaka_platform_desktop::{
    AppPaths, FileDialog, PageTurnSound, Preferences, RecentFiles, RfdFileDialog,
};
use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use crate::{HighlightRect, MainWindow, RecentDocument, SearchResult};

/// Long edge (in pixels) used when rasterizing a page for the reader stage.
const PAGE_RENDER_LONG_EDGE: f32 = 1400.0;
const PAGE_CACHE_MAX_PAGES: usize = 24;
const PAGE_CACHE_MAX_BYTES: usize = 160 * 1024 * 1024;
const FLIP_DURATION: Duration = Duration::from_millis(420);
const MIN_ZOOM: f32 = 0.5;
const MAX_ZOOM: f32 = 3.0;

/// Built-in fixture so the reader always has something to show on first launch.
const DEMO_PDF: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../shared/fixtures/demo.pdf"
));

pub struct AppState {
    engine: PustakaEngine<PdfiumBackend>,
    handle: Option<DocumentHandle>,
    session: Option<ReaderSession>,
    cache: PageCache,
    dialog: RfdFileDialog,
    paths: AppPaths,
    recent: RecentFiles,
    preferences: Preferences,
    sound: PageTurnSound,
    flip: Option<FlipState>,
    title: String,
    author: String,
    status: String,
    last_viewport: Viewport,
    last_fullscreen: bool,
    welcome_targets: Vec<WelcomeTarget>,
    search: SearchState,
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

        Self {
            engine,
            handle: None,
            session: None,
            cache: PageCache::default(),
            dialog: RfdFileDialog,
            paths,
            recent,
            preferences,
            sound: PageTurnSound::new(),
            flip: None,
            title: "Pustaka".to_string(),
            author: String::new(),
            status: "Open a PDF or choose a recent document to start reading.".to_string(),
            last_viewport: default_viewport(),
            last_fullscreen: false,
            welcome_targets: Vec::new(),
            search: SearchState::default(),
        }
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
}

/// Push session/engine state into the UI.
pub fn refresh(ui: &MainWindow, state: &mut AppState) {
    ui.set_app_version(format!("v{}", env!("CARGO_PKG_VERSION")).into());
    ui.set_app_license(env!("CARGO_PKG_LICENSE").into());
    ui.set_app_repository("github.com/ajaysinghnp/Pustaka".into());
    ui.set_sound_enabled(state.preferences.sound_enabled());
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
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
        refresh_welcome(ui, state);
        return;
    };

    ui.set_welcome(false);
    ui.set_spread(reader.spread);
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
        // Lifting the closed front cover previews the first real PDF page.
        let peek = if reader.page_count > 0 {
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
        // Lifting the closed back cover previews the last real PDF page.
        let peek = if reader.page_count > 0 {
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
) {
    match state.engine.open(&source) {
        Ok(handle) => {
            if let Some(old) = state.handle.take() {
                let _ = state.engine.close(old);
            }
            state.handle = Some(handle);
            state.cache.clear();
            state.flip = None;
            reset_search(ui, state);

            match state.engine.document_info(handle) {
                Ok(info) => {
                    state.session = Some(ReaderSession::new(info.page_count, viewport_from(ui)));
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

/// Open a document at `path`.
fn open_path(ui: &MainWindow, state: &mut AppState, path: PathBuf) {
    let display = path.display().to_string();
    let fallback = title_from_path(&path);
    open_source(
        ui,
        state,
        DocumentSource::Path(path.clone()),
        display,
        fallback,
        Some(path),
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
    );
}

/// Close the current document and return to the welcome page.
fn close_document(ui: &MainWindow, state: &mut AppState) {
    if let Some(handle) = state.handle.take() {
        let _ = state.engine.close(handle);
    }
    state.session = None;
    state.cache.clear();
    state.flip = None;
    state.title = "Pustaka".to_string();
    state.author = String::new();
    state.status = "Open a PDF or choose a recent document to start reading.".to_string();
    reset_search(ui, state);
    refresh(ui, state);
}

fn goto_page(ui: &MainWindow, state: &mut AppState, text: &str) {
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
    if state.flip.is_some() {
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

    let raw = (flip.started.elapsed().as_secs_f32() / FLIP_DURATION.as_secs_f32()).clamp(0.0, 1.0);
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
    }
}

/// Rotate every page currently visible in the session clockwise or
/// counter-clockwise by 90° and return a user-facing status message.
fn rotate_session_visible_pages(session: &mut ReaderSession, clockwise: bool) -> String {
    let visible = session.state().visible_pages;
    if visible.is_empty() {
        return "Open the book to rotate a page.".to_string();
    }
    for &page in &visible {
        session.dispatch(ReaderAction::RotatePage {
            page_index: page,
            clockwise,
        });
    }
    let first_page = visible[0];
    let rotation = session.page_rotation(first_page);
    let direction = if clockwise {
        "clockwise"
    } else {
        "counter-clockwise"
    };
    if visible.len() > 1 {
        format!(
            "Rotated {} pages {direction} ({rotation}° per page)",
            visible.len()
        )
    } else {
        format!("Rotated page {} {direction} ({rotation}°)", first_page + 1)
    }
}

/// Rotate every currently visible page clockwise or counter-clockwise by 90°.
/// Rotation is stored per page in the session so each page keeps its own
/// orientation as the reader navigates.
fn rotate_visible_pages(ui: &MainWindow, state: &mut AppState, clockwise: bool) {
    if state.flip.is_some() {
        return;
    }
    let Some(session) = state.session.as_mut() else {
        return;
    };
    let message = rotate_session_visible_pages(session, clockwise);
    state.status = message;
    refresh(ui, state);
}

/// Connect Slint callbacks to app logic.
pub fn wire(ui: &MainWindow, state: Rc<RefCell<AppState>>) {
    let weak = ui.as_weak();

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
                    rotate_visible_pages(&ui, &mut state, false);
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
                    rotate_visible_pages(&ui, &mut state, true);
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

    ui.on_quit_app(|| {
        let _ = slint::quit_event_loop();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn rotating_visible_pages_updates_both_and_wraps() {
        let mut session = spread_session(5);
        session.dispatch(ReaderAction::NextPage);
        assert_eq!(session.state().visible_pages, vec![0, 1]);

        let clockwise = rotate_session_visible_pages(&mut session, true);
        assert_eq!(clockwise, "Rotated 2 pages clockwise (90° per page)");
        assert_eq!(session.state().visible_page_rotations, vec![90, 90]);

        let counter = rotate_session_visible_pages(&mut session, false);
        assert_eq!(counter, "Rotated 2 pages counter-clockwise (0° per page)");
        assert_eq!(session.state().visible_page_rotations, vec![0, 0]);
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
    fn rotating_last_single_page_reports_one_page_and_ignores_cover() {
        let mut session = spread_session(5);
        for _ in 0..3 {
            session.dispatch(ReaderAction::NextPage);
        }
        assert_eq!(session.state().visible_pages, vec![4]);

        let message = rotate_session_visible_pages(&mut session, true);
        assert_eq!(message, "Rotated page 5 clockwise (90°)");
        assert_eq!(session.page_rotation(4), 90);
        assert_eq!(session.page_rotation(0), 0);

        session.dispatch(ReaderAction::NextPage);
        assert!(session.state().at_back_cover);
        let cover = rotate_session_visible_pages(&mut session, true);
        assert_eq!(cover, "Open the book to rotate a page.");
        assert_eq!(session.page_rotation(4), 90);
    }
}
