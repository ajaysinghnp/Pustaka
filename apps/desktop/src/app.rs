//! Desktop shell wiring: engine + session + Slint UI.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use pustaka_contract::{
    DocumentEngine, DocumentHandle, DocumentSource, PageIndex, PageInfo, PustakaError,
    ReaderAction, RenderRequest, RenderedPage, Viewport,
};
use pustaka_engine::{PdfiumBackend, PustakaEngine, ReaderSession};
use pustaka_platform_desktop::{AppPaths, FileDialog, RecentFiles, RfdFileDialog};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::MainWindow;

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
    flip: Option<FlipState>,
    title: String,
    status: String,
    last_viewport: Viewport,
    last_fullscreen: bool,
}

struct FlipState {
    target_page: PageIndex,
    forward: bool,
    started: Instant,
}

struct CachedPage {
    image: Image,
    bytes: usize,
}

#[derive(Default)]
struct PageCache {
    entries: HashMap<PageIndex, CachedPage>,
    order: VecDeque<PageIndex>,
    bytes: usize,
}

impl PageCache {
    fn get(&self, page_index: PageIndex) -> Option<Image> {
        self.entries
            .get(&page_index)
            .map(|entry| entry.image.clone())
    }

    fn insert(&mut self, page_index: PageIndex, image: Image, bytes: usize) {
        if self.entries.contains_key(&page_index) {
            return;
        }
        self.entries.insert(page_index, CachedPage { image, bytes });
        self.order.push_back(page_index);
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
        let mut engine = PustakaEngine::new(PdfiumBackend::new());

        let demo_source = DocumentSource::Bytes {
            name: Some("Pustaka Demo".to_string()),
            data: DEMO_PDF.to_vec(),
        };

        let (handle, status) = match engine.open(&demo_source) {
            Ok(handle) => (
                Some(handle),
                "Built-in demo document — use Open PDF to read your own files.".to_string(),
            ),
            Err(error) => (None, format!("Could not load PDF engine: {error}")),
        };

        let title = handle
            .and_then(|handle| engine.document_info(handle).ok())
            .and_then(|info| info.title)
            .unwrap_or_else(|| "Pustaka Demo Document".to_string());
        let session = handle.and_then(|handle| {
            engine
                .document_info(handle)
                .ok()
                .map(|info| ReaderSession::new(info.page_count, default_viewport()))
        });

        let paths = AppPaths::default_for_app();
        let recent = RecentFiles::load(&paths.recent_files_path());

        Self {
            engine,
            handle,
            session,
            cache: PageCache::default(),
            dialog: RfdFileDialog,
            paths,
            recent,
            flip: None,
            title,
            status,
            last_viewport: default_viewport(),
            last_fullscreen: false,
        }
    }

    /// Render a page image, reusing the per-document cache when possible.
    fn page_image(&mut self, page_index: PageIndex) -> Result<Image, PustakaError> {
        if let Some(image) = self.cache.get(page_index) {
            return Ok(image);
        }

        let handle = self
            .handle
            .ok_or(PustakaError::DocumentNotFound(DocumentHandle(0)))?;
        let page_info = self.engine.page_info(handle, page_index)?;
        let (width, height) = render_dimensions(&page_info);
        let request = RenderRequest::new(page_index, width, height);
        let rendered = self.engine.render_page(handle, &request)?;
        let bytes = rendered.pixels.len();
        let image = to_image(&rendered);
        self.cache.insert(page_index, image.clone(), bytes);
        Ok(image)
    }

    fn render_spread(
        &mut self,
        first_page: PageIndex,
    ) -> Result<(Image, Option<Image>), PustakaError> {
        let spread = self
            .session
            .as_ref()
            .map(|session| session.state().spread)
            .unwrap_or(false);
        let page_count = self
            .session
            .as_ref()
            .map(|session| session.page_count())
            .unwrap_or(0);

        let left = self.page_image(first_page)?;
        let right = if spread && first_page + 1 < page_count {
            Some(self.page_image(first_page + 1)?)
        } else {
            None
        };

        Ok((left, right))
    }
}

fn default_viewport() -> Viewport {
    Viewport {
        width_px: 1180.0,
        height_px: 764.0,
    }
}

fn render_dimensions(page_info: &PageInfo) -> (u32, u32) {
    let aspect = page_info.aspect_ratio().clamp(0.05, 20.0);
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

/// Push session/engine state into the UI.
pub fn refresh(ui: &MainWindow, state: &mut AppState) {
    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        ui.set_doc_title(state.title.clone().into());
        ui.set_status_text(state.status.clone().into());
        ui.set_can_prev(false);
        ui.set_can_next(false);
        ui.set_page_label("— / —".into());
        ui.set_page_input("1".into());
        return;
    };

    ui.set_spread(reader.spread);

    match state.render_spread(reader.current_page) {
        Ok((left, right)) => {
            ui.set_left_page(left);
            ui.set_right_page(right.unwrap_or_default());
        }
        Err(error) => {
            state.status = format!("Render error: {error}");
        }
    }

    if let Some(handle) = state.handle {
        if let Ok(page_info) = state.engine.page_info(handle, reader.current_page) {
            let aspect = page_info.aspect_ratio() * if reader.spread { 2.0 } else { 1.0 };
            ui.set_book_aspect(aspect);
        }
    }

    ui.set_page_label(format!("{} / {}", reader.current_page + 1, reader.page_count.max(1)).into());
    ui.set_page_input((reader.current_page + 1).to_string().into());
    ui.set_can_prev(reader.can_prev);
    ui.set_can_next(reader.can_next);
    ui.set_doc_title(state.title.clone().into());
    ui.set_status_text(state.status.clone().into());
    ui.set_flipping(state.flip.is_some());
    ui.set_at_cover(reader.current_page == 0 && state.flip.is_none());
    if let Some(flip) = &state.flip {
        ui.set_flip_forward(flip.forward);
    }
}

/// Open a document at `path`.
///
/// Callers must not hold the `RefCell` borrow while showing a native file
/// dialog; pick the path first, then call this.
fn open_path(ui: &MainWindow, state: &mut AppState, path: PathBuf) {
    match state.engine.open(&DocumentSource::Path(path.clone())) {
        Ok(handle) => {
            if let Some(old) = state.handle.take() {
                let _ = state.engine.close(old);
            }
            state.handle = Some(handle);
            state.cache.clear();
            state.flip = None;

            match state.engine.document_info(handle) {
                Ok(info) => {
                    state.session = Some(ReaderSession::new(info.page_count, viewport_from(ui)));
                    state.title = info
                        .title
                        .clone()
                        .filter(|title| !title.trim().is_empty())
                        .or_else(|| {
                            path.file_stem()
                                .map(|stem| stem.to_string_lossy().into_owned())
                        })
                        .unwrap_or_else(|| "Untitled".to_string());
                    let toc = if info.outline_available {
                        " · outline available"
                    } else {
                        ""
                    };
                    state.status =
                        format!("Opened {} ({} pages{toc})", path.display(), info.page_count);
                    state.recent.add(path);
                    let _ = state.paths.ensure();
                    let _ = state.recent.save(&state.paths.recent_files_path());
                    refresh(ui, state);
                }
                Err(error) => {
                    state.status = format!("Could not read document: {error}");
                    state.session = None;
                    ui.set_status_text(state.status.clone().into());
                }
            }
        }
        Err(error) => {
            state.status = format!("{error}");
            ui.set_status_text(state.status.clone().into());
        }
    }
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

fn start_flip(ui: &MainWindow, state: &mut AppState, forward: bool) {
    if state.flip.is_some() {
        return;
    }

    let Some(reader) = state.session.as_ref().map(|session| session.state()) else {
        return;
    };

    if forward && !reader.can_next {
        return;
    }
    if !forward && !reader.can_prev {
        return;
    }

    let step = if reader.spread { 2 } else { 1 };
    let target = if forward {
        reader.current_page.saturating_add(step)
    } else {
        reader.current_page.saturating_sub(step)
    };

    if target >= reader.page_count {
        return;
    }

    let old = state.render_spread(reader.current_page);
    let new = state.render_spread(target);

    match (old, new) {
        (Ok((old_left, old_right)), Ok((new_left, new_right))) => {
            ui.set_old_left_page(old_left);
            ui.set_old_right_page(old_right.unwrap_or_default());
            ui.set_left_page(new_left);
            ui.set_right_page(new_right.unwrap_or_default());
            ui.set_flip_forward(forward);
            ui.set_flip_progress(0.0);
            ui.set_flipping(true);

            state.flip = Some(FlipState {
                target_page: target,
                forward,
                started: Instant::now(),
            });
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
        let target = flip.target_page;
        ui.set_flip_progress(1.0);
        state.flip = None;
        ui.set_flipping(false);

        if let Some(session) = state.session.as_mut() {
            session.dispatch(ReaderAction::GoToPage(target));
        }
        refresh(ui, state);
    }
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

    ui.on_toggle_fullscreen({
        let weak = weak.clone();
        move || {
            if let Some(ui) = weak.upgrade() {
                toggle_fullscreen(&ui);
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
}
