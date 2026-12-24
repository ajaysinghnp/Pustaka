use pustaka_contract::{
    DocumentEngine, DocumentSource, PustakaError, RenderRequest, SearchOptions,
};
use pustaka_engine::{DemoBackend, PustakaEngine};

fn demo_engine(pages: u32) -> PustakaEngine<DemoBackend> {
    PustakaEngine::new(DemoBackend::new(pages))
}

fn demo_source() -> DocumentSource {
    DocumentSource::Bytes {
        name: Some("demo".to_string()),
        data: Vec::new(),
    }
}

#[test]
fn opens_demo_document_and_reports_info() {
    let mut engine = demo_engine(8);
    let handle = engine.open(&demo_source()).expect("demo document opens");
    let info = engine.document_info(handle).expect("info is available");
    assert_eq!(info.page_count, 8);
    assert_eq!(info.title.as_deref(), Some("Pustaka Demo Document"));
}

#[test]
fn rejects_real_sources_until_pdf_engine_lands() {
    let mut engine = demo_engine(8);
    let err = engine
        .open(&DocumentSource::Path("/tmp/not-a-demo.pdf".into()))
        .expect_err("demo backend rejects real PDFs");
    assert!(matches!(err, PustakaError::EngineUnavailable(_)));
}

#[test]
fn renders_rgba_page_of_requested_size() {
    let mut engine = demo_engine(4);
    let handle = engine.open(&demo_source()).unwrap();

    let rendered = engine
        .render_page(handle, &RenderRequest::new(2, 64, 90))
        .expect("page renders");

    assert_eq!(rendered.page_index, 2);
    assert_eq!(rendered.width, 64);
    assert_eq!(rendered.height, 90);
    assert_eq!(rendered.pixels.len(), rendered.expected_len());
    // Opaque paper: alpha channel is 255 everywhere.
    assert!(rendered.pixels.chunks_exact(4).all(|px| px[3] == 255));
}

#[test]
fn rejects_out_of_range_pages() {
    let mut engine = demo_engine(3);
    let handle = engine.open(&demo_source()).unwrap();

    let err = engine
        .render_page(handle, &RenderRequest::new(3, 32, 32))
        .expect_err("page 3 of 3 is out of range");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 3,
            page_count: 3
        }
    );
}

#[test]
fn search_on_demo_document_is_empty_but_validates_handle() {
    let mut engine = demo_engine(4);
    let handle = engine.open(&demo_source()).unwrap();
    let matches = engine
        .search(handle, "page", &SearchOptions::default())
        .expect("demo search succeeds");
    assert!(matches.is_empty());

    engine.close(handle).expect("close succeeds");
    let err = engine
        .search(handle, "page", &SearchOptions::default())
        .expect_err("closed handle rejected");
    assert_eq!(err, PustakaError::DocumentNotFound(handle));
}

#[test]
fn demo_page_text_is_empty_but_validates_pages() {
    let mut engine = demo_engine(3);
    let handle = engine.open(&demo_source()).unwrap();
    let text = engine.page_text(handle, 0).expect("demo page text");
    assert!(text.is_empty());

    let err = engine
        .page_text(handle, 3)
        .expect_err("out-of-range demo page");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 3,
            page_count: 3
        }
    );
}

#[test]
fn closing_removes_document() {
    let mut engine = demo_engine(3);
    let handle = engine.open(&demo_source()).unwrap();
    engine.close(handle).expect("close succeeds");
    let err = engine.document_info(handle).expect_err("handle is gone");
    assert_eq!(err, PustakaError::DocumentNotFound(handle));
}

#[test]
fn demo_page_links_are_empty_but_validate_pages() {
    let mut engine = demo_engine(3);
    let handle = engine.open(&demo_source()).unwrap();
    assert!(engine.page_links(handle, 0).expect("links").is_empty());
    let err = engine.page_links(handle, 3).expect_err("out of range");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 3,
            page_count: 3
        }
    );
}
