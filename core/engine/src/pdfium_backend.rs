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
    PdfBookmark, PdfDocument, PdfDocumentMetadataTagType, PdfPageRenderRotation, PdfRenderConfig,
    Pdfium, PdfiumError, PdfiumInternalError,
};
use pustaka_contract::{
    DocumentInfo, DocumentSource, OutlineItem, PageIndex, PageInfo, PustakaError, RenderRequest,
    RenderedPage,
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
        Ok(open
            .document
            .bookmarks()
            .iter()
            .map(|bookmark| collect_outline(&bookmark))
            .collect())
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

        let config = PdfRenderConfig::new()
            .set_target_width(target_width)
            .set_target_height(target_height)
            .rotate(rotation, true);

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

fn check_page_index(open: &OpenDocument, page_index: PageIndex) -> Result<(), PustakaError> {
    if page_index >= open.page_count {
        return Err(PustakaError::PageOutOfRange {
            page_index,
            page_count: open.page_count,
        });
    }
    Ok(())
}

fn collect_outline(bookmark: &PdfBookmark) -> OutlineItem {
    let title = bookmark.title().unwrap_or_default();
    let page_index = bookmark
        .destination()
        .and_then(|destination| destination.page_index().ok())
        .and_then(|index| u32::try_from(index).ok());
    let children = bookmark
        .iter_direct_children()
        .map(|child| collect_outline(&child))
        .collect();

    OutlineItem {
        title,
        page_index,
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
