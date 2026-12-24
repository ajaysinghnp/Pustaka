//! PDF backend boundary and the built-in demo backend.
//!
//! A real PDF engine (PDFium is the current candidate) implements
//! [`PdfBackend`]. Keeping this boundary narrow lets the core contract stay
//! stable when the engine changes or when a platform needs a different build.

use std::collections::HashMap;

use pustaka_contract::{
    DocumentInfo, DocumentSource, OutlineItem, PageIndex, PageInfo, PageLink, PageText,
    PustakaError, RenderRequest, RenderedPage, SearchMatch, SearchOptions,
};

/// Backend document identifier, scoped to one backend instance.
pub type BackendDocumentId = u64;

/// Swappable PDF engine.
///
/// Backends own their documents and only expose the operations the portable
/// core needs. All page indices are zero-based.
pub trait PdfBackend {
    /// Open a document and return a backend-scoped id.
    fn open(&mut self, source: &DocumentSource) -> Result<BackendDocumentId, PustakaError>;

    /// Release backend resources for a document.
    fn close(&mut self, document: BackendDocumentId);

    fn document_info(&self, document: BackendDocumentId) -> Result<DocumentInfo, PustakaError>;

    fn page_info(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageInfo, PustakaError>;

    fn outline(&self, document: BackendDocumentId) -> Result<Vec<OutlineItem>, PustakaError>;

    fn page_links(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<Vec<PageLink>, PustakaError>;

    fn search(
        &self,
        document: BackendDocumentId,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError>;

    /// Extract text and character geometry for one page.
    fn page_text(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageText, PustakaError>;

    fn render_page(
        &mut self,
        document: BackendDocumentId,
        request: &RenderRequest,
    ) -> Result<RenderedPage, PustakaError>;
}

// ---------------------------------------------------------------------------
// Demo backend
// ---------------------------------------------------------------------------

/// A synthetic backend used to exercise the reader UI before PDFium lands.
///
/// It accepts an empty in-memory source (the app's built-in demo document) and
/// rejects real paths/bytes with a clear "engine unavailable" error.
#[derive(Debug, Clone)]
pub struct DemoBackend {
    pages_per_document: u32,
    documents: HashMap<BackendDocumentId, u32>,
    next_id: BackendDocumentId,
}

impl DemoBackend {
    pub fn new(pages_per_document: u32) -> Self {
        Self {
            pages_per_document: pages_per_document.max(1),
            documents: HashMap::new(),
            next_id: 1,
        }
    }

    pub fn pages_per_document(&self) -> u32 {
        self.pages_per_document
    }

    fn pages(&self, document: BackendDocumentId) -> Result<u32, PustakaError> {
        self.documents
            .get(&document)
            .copied()
            .ok_or(PustakaError::DocumentNotFound(
                pustaka_contract::DocumentHandle(document),
            ))
    }
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::new(12)
    }
}

impl PdfBackend for DemoBackend {
    fn open(&mut self, source: &DocumentSource) -> Result<BackendDocumentId, PustakaError> {
        match source {
            DocumentSource::Bytes { data, .. } if data.is_empty() => {
                let id = self.next_id;
                self.next_id += 1;
                self.documents.insert(id, self.pages_per_document);
                Ok(id)
            }
            _ => Err(PustakaError::EngineUnavailable(
                "PDF engine is not integrated yet. The built-in demo document is \
                 available; PDFium integration is the next milestone."
                    .to_string(),
            )),
        }
    }

    fn close(&mut self, document: BackendDocumentId) {
        self.documents.remove(&document);
    }

    fn document_info(&self, document: BackendDocumentId) -> Result<DocumentInfo, PustakaError> {
        let page_count = self.pages(document)?;
        Ok(DocumentInfo {
            page_count,
            title: Some("Pustaka Demo Document".to_string()),
            author: Some("Pustaka".to_string()),
            outline_available: false,
        })
    }

    fn page_info(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageInfo, PustakaError> {
        let page_count = self.pages(document)?;
        if page_index >= page_count {
            return Err(PustakaError::PageOutOfRange {
                page_index,
                page_count,
            });
        }
        Ok(PageInfo::default())
    }

    fn outline(&self, _document: BackendDocumentId) -> Result<Vec<OutlineItem>, PustakaError> {
        Ok(Vec::new())
    }

    fn page_links(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<Vec<PageLink>, PustakaError> {
        let page_count = self.pages(document)?;
        if page_index >= page_count {
            return Err(PustakaError::PageOutOfRange {
                page_index,
                page_count,
            });
        }
        Ok(Vec::new())
    }

    fn search(
        &self,
        document: BackendDocumentId,
        query: &str,
        _options: &SearchOptions,
    ) -> Result<Vec<SearchMatch>, PustakaError> {
        // Synthetic demo pages contain drawn glyphs but no extractable text.
        let _ = self.pages(document)?;
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        Ok(Vec::new())
    }

    fn page_text(
        &self,
        document: BackendDocumentId,
        page_index: PageIndex,
    ) -> Result<PageText, PustakaError> {
        // Synthetic demo pages have drawn glyphs, not extractable text.
        let page_count = self.pages(document)?;
        if page_index >= page_count {
            return Err(PustakaError::PageOutOfRange {
                page_index,
                page_count,
            });
        }
        Ok(PageText::default())
    }

    fn render_page(
        &mut self,
        document: BackendDocumentId,
        request: &RenderRequest,
    ) -> Result<RenderedPage, PustakaError> {
        let page_count = self.pages(document)?;
        if request.page_index >= page_count {
            return Err(PustakaError::PageOutOfRange {
                page_index: request.page_index,
                page_count,
            });
        }

        let width = request.target_width.max(1);
        let height = request.target_height.max(1);
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        paint_demo_page(&mut pixels, width, height, request.page_index, page_count);

        Ok(RenderedPage {
            page_index: request.page_index,
            width,
            height,
            scale: 1.0,
            pixels,
        })
    }
}

const PAPER: Rgba = Rgba(246, 241, 231, 255);
const INK: Rgba = Rgba(38, 42, 50, 255);
const ACCENTS: [Rgba; 6] = [
    Rgba(214, 93, 76, 255),
    Rgba(58, 125, 168, 255),
    Rgba(74, 143, 110, 255),
    Rgba(176, 128, 60, 255),
    Rgba(112, 92, 160, 255),
    Rgba(52, 62, 84, 255),
];

#[derive(Debug, Clone, Copy)]
struct Rgba(u8, u8, u8, u8);

fn paint_demo_page(pixels: &mut [u8], width: u32, height: u32, page: u32, page_count: u32) {
    fill_rect(pixels, width, height, 0, 0, width, height, PAPER);

    let accent = ACCENTS[(page as usize) % ACCENTS.len()];
    let band = (height as f32 * 0.085) as u32;
    fill_rect(pixels, width, height, 0, 0, width, band, accent);
    fill_rect(
        pixels,
        width,
        height,
        0,
        height.saturating_sub(band),
        width,
        band,
        accent,
    );

    // Thin frame.
    let frame = (width.min(height) as f32 * 0.012).max(1.0) as u32;
    let inset = (width.min(height) as f32 * 0.05) as u32;
    stroke_rect(
        pixels,
        width,
        height,
        inset,
        inset,
        width.saturating_sub(inset * 2),
        height.saturating_sub(inset * 2),
        frame,
        accent,
    );

    // Big page number.
    let label = format!("{}", page + 1);
    let scale = (width.min(height) as f32 * 0.11).max(6.0);
    let digit_w = 5.0 * scale;
    let digit_h = 7.0 * scale;
    let gap = scale;
    let total_w = label.len() as f32 * digit_w + (label.len().saturating_sub(1) as f32) * gap;
    let start_x = (width as f32 - total_w) / 2.0;
    let start_y = (height as f32 - digit_h) / 2.0;

    for (i, ch) in label.chars().enumerate() {
        if let Some(bits) = digit_bits(ch) {
            let x = start_x + i as f32 * (digit_w + gap);
            draw_digit(pixels, width, height, x, start_y, scale, bits, INK);
        }
    }

    // Footer marker: page / total in block form is overkill; use a simple rule.
    let rule_y = height as f32 * 0.78;
    let rule_w = width as f32 * 0.18;
    fill_rect(
        pixels,
        width,
        height,
        ((width as f32 - rule_w) / 2.0) as u32,
        rule_y as u32,
        rule_w as u32,
        (scale * 0.18).max(1.0) as u32,
        accent,
    );

    // Reading-progress bar along the bottom edge.
    let block = (width as f32 * 0.012).max(2.0) as u32;
    let progress_w = ((page + 1) as f32 / page_count.max(1) as f32 * width as f32 * 0.55) as u32;
    fill_rect(
        pixels,
        width,
        height,
        inset,
        height.saturating_sub(inset + block),
        progress_w,
        block,
        accent,
    );
}

fn digit_bits(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_digit(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    x: f32,
    y: f32,
    scale: f32,
    bits: [u8; 7],
    color: Rgba,
) {
    for (row, bits) in bits.iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                let px = x + col as f32 * scale;
                let py = y + row as f32 * scale;
                fill_rect(
                    pixels,
                    width,
                    height,
                    px as u32,
                    py as u32,
                    scale.ceil() as u32,
                    scale.ceil() as u32,
                    color,
                );
            }
        }
    }
}

fn stroke_rect(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    thickness: u32,
    color: Rgba,
) {
    fill_rect(pixels, width, height, x, y, w, thickness, color);
    fill_rect(
        pixels,
        width,
        height,
        x,
        y + h.saturating_sub(thickness),
        w,
        thickness,
        color,
    );
    fill_rect(pixels, width, height, x, y, thickness, h, color);
    fill_rect(
        pixels,
        width,
        height,
        x + w.saturating_sub(thickness),
        y,
        thickness,
        h,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    color: Rgba,
) {
    if width == 0 || height == 0 {
        return;
    }
    let x0 = x.min(width);
    let y0 = y.min(height);
    let x1 = x.saturating_add(w).min(width);
    let y1 = y.saturating_add(h).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for py in y0..y1 {
        for px in x0..x1 {
            let idx = ((py * width + px) * 4) as usize;
            pixels[idx] = color.0;
            pixels[idx + 1] = color.1;
            pixels[idx + 2] = color.2;
            pixels[idx + 3] = color.3;
        }
    }
}
