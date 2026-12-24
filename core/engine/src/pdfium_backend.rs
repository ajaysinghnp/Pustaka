//! PDFium-backed [`PdfBackend`].
//!
//! The `libpdfium` shared library is loaded dynamically at runtime so the same
//! binary can run on Windows, macOS, and Linux with the platform library
//! bundled or supplied through `PDFIUM_LIB_PATH`.
//!
//! Resolution order:
//! 1. `PDFIUM_LIB_PATH` environment variable (explicit file path).
//! 2. Next to the executable (`libpdfium.*` / `pdfium.dll`, plus `lib/`,
//!    `bin/`, `pdfium/`, and macOS `../Frameworks`).
//! 3. Development vendor directory `shared/vendor/pdfium/<platform>/lib/`
//!    found from the current directory, executable ancestors, or the crate
//!    manifest directory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::{
    PdfAction, PdfBookmark, PdfDestination, PdfDocument, PdfDocumentMetadataTagType,
    PdfPageRenderRotation, PdfRenderConfig, PdfSearchDirection, PdfSearchOptions, Pdfium,
    PdfiumError, PdfiumInternalError,
};
use pustaka_contract::{
    DocumentInfo, DocumentSource, LinkTarget, NormalizedRect, OutlineItem, PageIndex, PageInfo,
    PageLink, PageText, PageTextChar, PustakaError, RenderRequest, RenderedPage, SearchMatch,
    SearchOptions,
};

use crate::backend::{BackendDocumentId, PdfBackend};

/// PDFium release used by `scripts/fetch-pdfium.sh` and the `pdfium_8179`
/// bindings feature.
pub const PDFIUM_RELEASE: &str = "8179";

/// Backend that renders real PDF documents through Google's PDFium.
pub struct PdfiumBackend {
    pdfium: Option<&'static Pdfium>,
    init_error: Option<String>,
    documents: HashMap<BackendDocumentId, OpenDocument>,
    next_id: BackendDocumentId,
}

struct OpenDocument {
    document: PdfDocument<'static>,
    page_count: u32,
}

impl PdfiumBackend {
    /// Create a backend, attempting to load PDFium immediately.
    ///
    /// If the library cannot be found the backend is still constructed; `open`
    /// returns [`PustakaError::EngineUnavailable`] with the resolution details.
    /// This lets the app shell start and surface a helpful status message.
    pub fn new() -> Self {
        let (pdfium, init_error) = match load_pdfium() {
            Ok(pdfium) => (Some(pdfium), None),
            Err(message) => (None, Some(message)),
        };

        Self {
            pdfium,
            init_error,
            documents: HashMap::new(),
            next_id: 1,
        }
    }

    fn pdfium(&self) -> Result<&'static Pdfium, PustakaError> {
        self.pdfium.ok_or_else(|| {
            PustakaError::EngineUnavailable(
                self.init_error
                    .clone()
                    .unwrap_or_else(|| "PDFium library is unavailable".to_string()),
            )
        })
    }

    fn document(&self, document: BackendDocumentId) -> Result<&OpenDocument, PustakaError> {
        self.documents
            .get(&document)
            .ok_or(PustakaError::DocumentNotFound(
                pustaka_contract::DocumentHandle(document),
            ))
    }
}

impl Default for PdfiumBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PdfBackend for PdfiumBackend {
    fn open(&mut self, source: &DocumentSource) -> Result<BackendDocumentId, PustakaError> {
        let pdfium = self.pdfium()?;

        let document = match source {
            DocumentSource::Path(path) => {
                if !path.is_file() {
                    return Err(PustakaError::InvalidSource(format!(
                        "file not found: {}",
                        path.display()
                    )));
                }
                pdfium
                    .load_pdf_from_file(path, None)
                    .map_err(map_open_error)?
            }
            DocumentSource::Bytes { data, .. } => {
                if data.is_empty() {
                    return Err(PustakaError::InvalidSource(
                        "document bytes are empty".to_string(),
                    ));
                }
                pdfium
                    .load_pdf_from_byte_vec(data.clone(), None)
                    .map_err(map_open_error)?
            }
        };

        let page_count = u32::try_from(document.pages().len()).map_err(|_| {
            PustakaError::DocumentOpen("document has an invalid page count".to_string())
        })?;
        if page_count == 0 {
            return Err(PustakaError::DocumentOpen(
                "document has no pages".to_string(),
            ));
        }

        let id = self.next_id;
        self.next_id += 1;
        self.documents.insert(
            id,
            OpenDocument {
                document,
                page_count,
            },
        );
        Ok(id)
    }

    fn close(&mut self, document: BackendDocumentId) {
        self.documents.remove(&document);
    }

    fn document_info(&self, document: BackendDocumentId) -> Result<DocumentInfo, PustakaError> {
        let open = self.document(document)?;
        let metadata = open.document.metadata();

        let title = metadata
            .get(PdfDocumentMetadataTagType::Title)
            .map(|tag| tag.value().trim().to_string())
            .filter(|value| !value.is_empty());
        let author = metadata
            .get(PdfDocumentMetadataTagType::Author)
            .map(|tag| tag.value().trim().to_string())
            .filter(|value| !value.is_empty());
        let outline_available = open.document.bookmarks().iter().next().is_some();

        Ok(DocumentInfo {
            page_count: open.page_count,
            title,
            author,
            outline_available,
        })
    }

    fn page_info(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageInfo, PustakaError> {
        let open = self.document(document)?;
        check_page_index(open, page_index)?;

        let page = open
            .document
            .pages()
            .get(page_index as i32)
            .map_err(map_render_error)?;
        let rotation = page.rotation().map(rotation_to_degrees).unwrap_or(0);

        // PDFium reports page dimensions already rotated; the contract keeps
        // the unrotated geometry and applies `rotation` separately.
        let display_width = page.width().value;
        let display_height = page.height().value;
        let (width_pt, height_pt) = if rotation % 180 == 90 {
            (display_height, display_width)
        } else {
            (display_width, display_height)
        };

        Ok(PageInfo {
            width_pt,
            height_pt,
            rotation,
        })
    }

    fn outline(&self, document: BackendDocumentId) -> Result<Vec<OutlineItem>, PustakaError> {
        let open = self.document(document)?;
        // `bookmarks().iter()` walks every descendant; start at the first
        // top-level bookmark and follow siblings so children are collected
        // recursively exactly once.
        let mut outline = Vec::new();
        let mut bookmark = open.document.bookmarks().root();
        while let Some(current) = bookmark {
            outline.push(collect_outline(&current, open.page_count));
            bookmark = current.next_sibling();
        }
        Ok(outline)
    }

    fn page_links(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<Vec<PageLink>, PustakaError> {
        let open = self.document(document)?;
        check_page_index(open, page_index)?;

        let page = open
            .document
            .pages()
            .get(page_index as i32)
            .map_err(map_render_error)?;

        let display_width = page.width().value;
        let display_height = page.height().value;
        if display_width <= 0.0 || display_height <= 0.0 {
            return Ok(Vec::new());
        }
        let rotation = page.rotation().map(rotation_to_degrees).unwrap_or(0);
        let (unrotated_width, unrotated_height) = if rotation % 180 == 90 {
            (display_height, display_width)
        } else {
            (display_width, display_height)
        };

        let mut links = Vec::new();
        for link in page.links().iter() {
            let Some(target) = link_target(&link, open.page_count) else {
                continue;
            };
            let Ok(rect) = link.rect() else {
                continue;
            };
            let Some(normalized) = normalized_text_rect(
                rect.left().value,
                rect.right().value,
                rect.bottom().value,
                rect.top().value,
                unrotated_width,
                unrotated_height,
                rotation,
            ) else {
                continue;
            };
            links.push(PageLink {
                rect: normalized,
                target,
            });
        }
        Ok(links)
    }

    fn search(
        &self,
        document: BackendDocumentId,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError> {
        let open = self.document(document)?;
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }

        let pdfium_options = PdfSearchOptions::new()
            .match_case(options.match_case)
            .match_whole_word(options.match_whole_word);
        let mut matches = Vec::new();

        for page_index in 0..open.page_count {
            let page = open
                .document
                .pages()
                .get(page_index as i32)
                .map_err(map_render_error)?;
            let text = page
                .text()
                .map_err(|error| PustakaError::SearchFailed(error.to_string()))?;
            if text.is_empty() {
                continue;
            }

            // PDFium exposes page width/height in display orientation; text
            // bounds are in the unrotated page coordinate space, bottom-left
            // origin. Convert them to display-normalized, top-left rectangles.
            let display_width = page.width().value;
            let display_height = page.height().value;
            if display_width <= 0.0 || display_height <= 0.0 {
                continue;
            }
            let rotation = page.rotation().map(rotation_to_degrees).unwrap_or(0);
            let (unrotated_width, unrotated_height) = if rotation % 180 == 90 {
                (display_height, display_width)
            } else {
                (display_width, display_height)
            };

            // Capture per-page characters once so each match gets a snippet
            // anchored to its own character range instead of the first
            // occurrence of the query on the page.
            let page_chars: Vec<char> = text
                .chars()
                .iter()
                .map(|ch| ch.unicode_char().unwrap_or('\u{FFFD}'))
                .collect();
            let search = text
                .search(query, &pdfium_options)
                .map_err(|error| PustakaError::SearchFailed(error.to_string()))?;

            for segments in search.iter(PdfSearchDirection::SearchForward) {
                let mut rects = Vec::new();
                let mut matched = String::new();
                let mut char_start = None;
                let mut char_end = None;
                for segment in segments.iter() {
                    let bounds = segment.bounds();
                    if let Some(rect) = normalized_text_rect(
                        bounds.left().value,
                        bounds.right().value,
                        bounds.bottom().value,
                        bounds.top().value,
                        unrotated_width,
                        unrotated_height,
                        rotation,
                    ) {
                        rects.push(rect);
                    }
                    if let Ok(chars) = segment.chars() {
                        if let Some(first) = chars.first_char_index() {
                            char_start.get_or_insert(first);
                        }
                        if let Some(last) = chars.last_char_index() {
                            char_end = Some(last);
                        }
                    }
                    matched.push_str(&segment.text());
                }

                let snippet = match (char_start, char_end) {
                    (Some(start), Some(end)) if start <= end && end < page_chars.len() => {
                        build_snippet(&page_chars, start, end)
                    }
                    _ => collapse_whitespace(&matched),
                };
                if snippet.is_empty() && rects.is_empty() {
                    continue;
                }
                matches.push(SearchMatch {
                    page_index,
                    snippet,
                    rects,
                });
            }
        }

        Ok(matches)
    }

    fn page_text(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageText, PustakaError> {
        let open = self.document(document)?;
        check_page_index(open, page_index)?;

        let page = open
            .document
            .pages()
            .get(page_index as i32)
            .map_err(|error| PustakaError::TextExtractionFailed(error.to_string()))?;
        let text = page
            .text()
            .map_err(|error| PustakaError::TextExtractionFailed(error.to_string()))?;
        if text.is_empty() {
            return Ok(PageText::default());
        }

        let display_width = page.width().value;
        let display_height = page.height().value;
        if display_width <= 0.0 || display_height <= 0.0 {
            return Err(PustakaError::TextExtractionFailed(
                "page has invalid dimensions".to_string(),
            ));
        }
        let rotation = page.rotation().map(rotation_to_degrees).unwrap_or(0);
        let (unrotated_width, unrotated_height) = if rotation % 180 == 90 {
            (display_height, display_width)
        } else {
            (display_width, display_height)
        };

        let mut chars = Vec::with_capacity(text.chars().len());
        for item in text.chars().iter() {
            let ch = item.unicode_char().unwrap_or('\u{FFFD}');
            let rect = match item.loose_bounds() {
                Ok(bounds) => normalized_text_rect(
                    bounds.left().value,
                    bounds.right().value,
                    bounds.bottom().value,
                    bounds.top().value,
                    unrotated_width,
                    unrotated_height,
                    rotation,
                )
                .unwrap_or_default(),
                Err(_) => NormalizedRect::default(),
            };
            chars.push(PageTextChar { ch, rect });
        }
        Ok(PageText { chars })
    }

    fn render_page(
        &mut self,
        document: BackendDocumentId,
        request: &RenderRequest,
    ) -> Result<RenderedPage, PustakaError> {
        let open = self.document(document)?;
        check_page_index(open, request.page_index)?;

        let page = open
            .document
            .pages()
            .get(request.page_index as i32)
            .map_err(map_render_error)?;

        // PDFium's rendered page already includes the intrinsic page rotation;
        // the config rotation is applied on top for caller-requested rotation.
        let rotation = rotation_from_degrees(request.rotation % 360);

        let target_width = request.target_width.max(1) as i32;
        let target_height = request.target_height.max(1) as i32;

        let config = if request.rotation % 360 == 0 {
            PdfRenderConfig::new()
                .set_target_width(target_width)
                .set_target_height(target_height)
        } else {
            // The auto-scaling path swaps source dimensions when rotation
            // constraints are enabled, which mis-sizes the output bitmap.
            // The caller already supplied target dimensions for the rotated
            // display aspect, so render directly to that fixed size.
            PdfRenderConfig::new()
                .set_fixed_size(target_width, target_height)
                .rotate(rotation, false)
        };

        let bitmap = page.render_with_config(&config).map_err(map_render_error)?;
        let width = bitmap.width().max(1) as u32;
        let height = bitmap.height().max(1) as u32;
        let mut pixels = bitmap.as_rgba_bytes();
        if pixels.len() != width as usize * height as usize * 4 {
            return Err(PustakaError::RenderFailed(format!(
                "unexpected bitmap buffer size {} for {width}x{height}",
                pixels.len()
            )));
        }
        // PDFium's transparent regions are cleared to white by the render
        // config; force opaque alpha so the page composites cleanly in the UI.
        for pixel in pixels.chunks_exact_mut(4) {
            pixel[3] = 255;
        }

        Ok(RenderedPage {
            page_index: request.page_index,
            width,
            height,
            scale: width as f32 / page.width().value.max(1.0),
            pixels,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn normalized_text_rect(
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    page_width: f32,
    page_height: f32,
    rotation: u16,
) -> Option<NormalizedRect> {
    if page_width <= 0.0 || page_height <= 0.0 {
        return None;
    }

    // Unrotated page coordinates use a bottom-left origin. Flip to a
    // top-left normalized rectangle before applying the intrinsic rotation.
    let ux0 = (left / page_width).clamp(0.0, 1.0);
    let ux1 = (right / page_width).clamp(0.0, 1.0);
    let uy0 = ((page_height - top) / page_height).clamp(0.0, 1.0);
    let uy1 = ((page_height - bottom) / page_height).clamp(0.0, 1.0);
    let x = ux0.min(ux1);
    let y = uy0.min(uy1);
    let width = (ux1 - ux0).abs();
    let height = (uy1 - uy0).abs();
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let (x, y, width, height) = match rotation % 360 {
        90 => (1.0 - (y + height), x, height, width),
        180 => (1.0 - (x + width), 1.0 - (y + height), width, height),
        270 => (y, 1.0 - (x + width), height, width),
        _ => (x, y, width, height),
    };

    Some(NormalizedRect {
        x: x.clamp(0.0, 1.0),
        y: y.clamp(0.0, 1.0),
        width: width.clamp(0.0, 1.0),
        height: height.clamp(0.0, 1.0),
    })
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn build_snippet(page_chars: &[char], start: usize, end: usize) -> String {
    let before_count = 36usize;
    let after_count = 84usize;
    let slice_start = start.saturating_sub(before_count);
    let slice_end = end.saturating_add(after_count + 1).min(page_chars.len());
    if slice_start >= slice_end || slice_start >= page_chars.len() {
        return String::new();
    }

    let raw: String = page_chars[slice_start..slice_end].iter().collect();
    let mut snippet = collapse_whitespace(&raw);
    if slice_start > 0 {
        snippet.insert(0, '…');
    }
    if slice_end < page_chars.len() {
        snippet.push('…');
    }
    if snippet.chars().count() > 150 {
        let mut shortened: String = snippet.chars().take(149).collect();
        shortened.push('…');
        snippet = shortened;
    }
    snippet
}

fn check_page_index(open: &OpenDocument, page_index: PageIndex) -> Result<(), PustakaError> {
    if page_index >= open.page_count {
        return Err(PustakaError::PageOutOfRange {
            page_index,
            page_count: open.page_count,
        });
    }
    Ok(())
}

fn destination_page(destination: &PdfDestination<'_>, page_count: u32) -> Option<PageIndex> {
    let page = u32::try_from(destination.page_index().ok()?).ok()?;
    (page < page_count).then_some(page)
}

fn sanitize_uri(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Resolve the actionable target of a PDF link annotation. Unsupported
/// action types (launch/remote/embedded) are ignored so shells never execute
/// arbitrary local commands from untrusted PDFs.
fn link_target(link: &pdfium_render::prelude::PdfLink<'_>, page_count: u32) -> Option<LinkTarget> {
    if let Some(destination) = link.destination() {
        if let Some(page) = destination_page(&destination, page_count) {
            return Some(LinkTarget::Page(page));
        }
    }
    match link.action()? {
        PdfAction::LocalDestination(action) => {
            let destination = action.destination().ok()?;
            destination_page(&destination, page_count).map(LinkTarget::Page)
        }
        PdfAction::Uri(action) => action
            .uri()
            .ok()
            .and_then(|uri| sanitize_uri(&uri))
            .map(LinkTarget::Uri),
        PdfAction::RemoteDestination(_)
        | PdfAction::EmbeddedDestination(_)
        | PdfAction::Launch(_)
        | PdfAction::Unsupported(_) => None,
    }
}

fn outline_target(bookmark: &PdfBookmark, page_count: u32) -> (Option<PageIndex>, Option<String>) {
    let mut page_index = bookmark
        .destination()
        .and_then(|destination| destination_page(&destination, page_count));
    let mut url = None;

    if let Some(action) = bookmark.action() {
        match action {
            PdfAction::LocalDestination(local) => {
                if page_index.is_none() {
                    page_index = local
                        .destination()
                        .ok()
                        .and_then(|destination| destination_page(&destination, page_count));
                }
            }
            PdfAction::Uri(uri_action) => {
                if let Ok(uri) = uri_action.uri() {
                    url = sanitize_uri(&uri);
                }
            }
            PdfAction::RemoteDestination(_)
            | PdfAction::EmbeddedDestination(_)
            | PdfAction::Launch(_)
            | PdfAction::Unsupported(_) => {}
        }
    }

    if page_index.is_some() {
        url = None;
    }
    (page_index, url)
}

fn collect_outline(bookmark: &PdfBookmark, page_count: u32) -> OutlineItem {
    let title = bookmark.title().unwrap_or_default();
    let (page_index, url) = outline_target(bookmark, page_count);
    let children = bookmark
        .iter_direct_children()
        .map(|child| collect_outline(&child, page_count))
        .collect();

    OutlineItem {
        title,
        page_index,
        url,
        children,
    }
}

fn rotation_to_degrees(rotation: PdfPageRenderRotation) -> u16 {
    match rotation {
        PdfPageRenderRotation::None => 0,
        PdfPageRenderRotation::Degrees90 => 90,
        PdfPageRenderRotation::Degrees180 => 180,
        PdfPageRenderRotation::Degrees270 => 270,
    }
}

fn rotation_from_degrees(degrees: u16) -> PdfPageRenderRotation {
    match degrees % 360 {
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}

fn map_open_error(error: PdfiumError) -> PustakaError {
    match error {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            PustakaError::PasswordRequired
        }
        PdfiumError::IoError(error) => PustakaError::Io(error.to_string()),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FileError) => {
            PustakaError::InvalidSource("could not read the document file".to_string())
        }
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
            PustakaError::InvalidSource("file is not a valid PDF document".to_string())
        }
        other => PustakaError::DocumentOpen(other.to_string()),
    }
}

fn map_render_error(error: PdfiumError) -> PustakaError {
    PustakaError::RenderFailed(error.to_string())
}

fn load_pdfium() -> Result<&'static Pdfium, String> {
    static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();

    match PDFIUM.get_or_init(init_pdfium) {
        Ok(pdfium) => Ok(pdfium),
        Err(message) => Err(message.clone()),
    }
}

fn init_pdfium() -> Result<Pdfium, String> {
    let path = resolve_pdfium_library().ok_or_else(|| {
        format!(
            "PDFium library not found (expected {LIB_NAME}). Run \
             `scripts/fetch-pdfium.sh` for local development, bundle {LIB_NAME} \
             next to the app executable, or set PDFIUM_LIB_PATH."
        )
    })?;

    let bindings = Pdfium::bind_to_library(&path)
        .map_err(|error| format!("failed to load PDFium from {}: {error}", path.display()))?;
    Ok(Pdfium::new(bindings))
}

#[cfg(target_os = "macos")]
const LIB_NAME: &str = "libpdfium.dylib";
#[cfg(target_os = "windows")]
const LIB_NAME: &str = "pdfium.dll";
#[cfg(all(unix, not(target_os = "macos")))]
const LIB_NAME: &str = "libpdfium.so";
#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
const LIB_NAME: &str = "libpdfium";

fn platform_dir() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("windows", "x86_64") => Some("win-x64"),
        ("windows", "aarch64") => Some("win-arm64"),
        ("windows", "x86") => Some("win-x86"),
        _ => None,
    }
}

fn resolve_pdfium_library() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PDFIUM_LIB_PATH").map(PathBuf::from) {
        if is_usable_library(&path) {
            return Some(path);
        }
    }

    candidate_library_paths()
        .into_iter()
        .find(|candidate| is_usable_library(candidate))
}

fn is_usable_library(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|metadata| metadata.is_file() && metadata.len() > 0)
        .unwrap_or(false)
}

fn candidate_library_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let vendor_subdir = platform_dir().map(|platform| {
        PathBuf::from("shared")
            .join("vendor")
            .join("pdfium")
            .join(platform)
    });

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            // Packaged layouts: library beside the binary or in platform dirs.
            candidates.push(exe_dir.join(LIB_NAME));
            candidates.push(exe_dir.join("lib").join(LIB_NAME));
            candidates.push(exe_dir.join("bin").join(LIB_NAME));
            candidates.push(exe_dir.join("pdfium").join(LIB_NAME));
            if let Some(contents) = exe_dir.parent() {
                candidates.push(contents.join("Frameworks").join(LIB_NAME));
                candidates.push(contents.join("Resources").join(LIB_NAME));
            }
            if let Some(parent) = exe_dir.parent() {
                candidates.push(parent.join("lib").join(LIB_NAME));
                candidates.push(parent.join("bin").join(LIB_NAME));
            }

            // Development layout: walk up from target/debug to the repo root.
            if let Some(vendor_subdir) = &vendor_subdir {
                let mut current = Some(exe_dir);
                for _ in 0..5 {
                    let Some(dir) = current else { break };
                    let vendor = dir.join(vendor_subdir);
                    candidates.push(vendor.join("lib").join(LIB_NAME));
                    candidates.push(vendor.join("bin").join(LIB_NAME));
                    candidates.push(vendor.join(LIB_NAME));
                    current = dir.parent();
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        if let Some(vendor_subdir) = &vendor_subdir {
            let vendor = cwd.join(vendor_subdir);
            candidates.push(vendor.join("lib").join(LIB_NAME));
            candidates.push(vendor.join("bin").join(LIB_NAME));
            candidates.push(vendor.join(LIB_NAME));
        }
        candidates.push(cwd.join(LIB_NAME));
        candidates.push(cwd.join("lib").join(LIB_NAME));
    }

    if let Some(vendor_subdir) = &vendor_subdir {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Some(repo_root) = manifest.parent().and_then(Path::parent) {
            let vendor = repo_root.join(vendor_subdir);
            candidates.push(vendor.join("lib").join(LIB_NAME));
            candidates.push(vendor.join("bin").join(LIB_NAME));
            candidates.push(vendor.join(LIB_NAME));
        }
    }

    candidates
}
