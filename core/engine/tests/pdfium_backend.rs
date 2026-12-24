use std::path::PathBuf;

use pustaka_contract::{
    DocumentEngine, DocumentSource, PustakaError, RenderRequest, SearchOptions,
};
use pustaka_engine::{PdfiumBackend, PustakaEngine};

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/demo.pdf")
}

fn engine_or_skip() -> Option<PustakaEngine<PdfiumBackend>> {
    let mut engine = PustakaEngine::new(PdfiumBackend::new());
    match engine.open(&DocumentSource::Bytes {
        name: Some("probe".to_string()),
        data: vec![b'%'],
    }) {
        Err(PustakaError::EngineUnavailable(message)) => {
            eprintln!("skipping PDFium test: {message}");
            None
        }
        _ => Some(engine),
    }
}

#[test]
fn opens_fixture_from_path_and_reports_info() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("demo fixture opens");

    let info = engine.document_info(handle).expect("document info");
    assert_eq!(info.page_count, 12);
    assert_eq!(info.title.as_deref(), Some("Pustaka Demo Document"));
    assert_eq!(info.author.as_deref(), Some("Pustaka"));
    assert!(info.outline_available);

    let outline = engine.outline(handle).expect("outline");
    assert_eq!(outline.len(), 2);
    assert_eq!(outline[0].title, "Cover");
    assert_eq!(outline[0].page_index, Some(0));
    assert_eq!(outline[1].title, "Page 6");
    assert_eq!(outline[1].page_index, Some(5));
}

#[test]
fn opens_fixture_from_bytes() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let bytes = std::fs::read(fixture_path()).expect("fixture readable");
    let handle = engine
        .open(&DocumentSource::Bytes {
            name: Some("demo.pdf".to_string()),
            data: bytes,
        })
        .expect("bytes open");
    assert_eq!(engine.document_info(handle).expect("info").page_count, 12);
}

#[test]
fn reports_page_geometry_and_renders_opaque_rgba() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");

    let page_info = engine.page_info(handle, 0).expect("page info");
    assert!((page_info.width_pt - 595.0).abs() < 0.5);
    assert!((page_info.height_pt - 842.0).abs() < 0.5);
    assert_eq!(page_info.rotation, 0);

    let rendered = engine
        .render_page(handle, &RenderRequest::new(0, 300, 424))
        .expect("page renders");
    assert_eq!(rendered.width, 300);
    assert_eq!(rendered.height, 424);
    assert_eq!(rendered.pixels.len(), rendered.expected_len());
    assert!(rendered.pixels.chunks_exact(4).all(|px| px[3] == 255));

    // The fixture has a colored header band; make sure rendering actually
    // produced non-white content in the right RGBA channel order.
    let colored_pixels = rendered
        .pixels
        .chunks_exact(4)
        .filter(|px| px[0] != 255 || px[1] != 255 || px[2] != 255)
        .count();
    assert!(colored_pixels > 1000, "rendered page looks blank");

    let band_idx = (10 * rendered.width as usize + 150) * 4;
    let (r, g, b) = (
        rendered.pixels[band_idx],
        rendered.pixels[band_idx + 1],
        rendered.pixels[band_idx + 2],
    );
    assert!(
        r > 150 && g < 140 && b < 120,
        "expected red header band at top, got ({r}, {g}, {b})"
    );
}

#[test]
fn honors_intrinsic_page_rotation() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let rotated =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/rotated.pdf");
    let handle = engine
        .open(&DocumentSource::Path(rotated))
        .expect("rotated fixture opens");

    let info = engine.page_info(handle, 0).expect("page info");
    assert_eq!(info.rotation, 90);
    // Displayed aspect ratio swaps width and height.
    assert!(info.aspect_ratio() > 1.0);

    // Request dimensions matching the displayed (landscape) orientation.
    let rendered = engine
        .render_page(handle, &RenderRequest::new(0, 420, 300))
        .expect("rotated page renders");
    assert_eq!(rendered.width, 420);
    assert_eq!(rendered.height, 300);

    let pixel = |x: usize, y: usize| {
        let idx = (y * rendered.width as usize + x) * 4;
        (
            rendered.pixels[idx],
            rendered.pixels[idx + 1],
            rendered.pixels[idx + 2],
        )
    };
    // The red marker sits in the PDF's bottom-left corner. After a 90° clockwise
    // page rotation it appears in the top-left of the landscape render.
    let top_left = pixel(10, 10);
    assert!(
        top_left.0 > 180 && top_left.1 < 80 && top_left.2 < 80,
        "expected red marker at top-left, got {top_left:?}"
    );
    let bottom_left = pixel(10, 290);
    assert!(
        bottom_left.0 > 180 && bottom_left.1 > 180,
        "expected light background at bottom-left, got {bottom_left:?}"
    );
}

#[test]
fn applies_requested_rotation_to_unrotated_page() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");

    // Demo page is portrait A4; rotating 90° clockwise makes it landscape.
    let rendered = engine
        .render_page(
            handle,
            &RenderRequest {
                rotation: 90,
                ..RenderRequest::new(0, 420, 300)
            },
        )
        .expect("rotated page renders");
    assert_eq!(rendered.width, 420);
    assert_eq!(rendered.height, 300);

    let pixel = |x: usize, y: usize| {
        let idx = (y * rendered.width as usize + x) * 4;
        (
            rendered.pixels[idx],
            rendered.pixels[idx + 1],
            rendered.pixels[idx + 2],
        )
    };
    // The red header band originally sits along the top edge; a 90° clockwise
    // turn places it along the right edge.
    let right_band = pixel(410, 80);
    assert!(
        right_band.0 > 150 && right_band.1 < 140 && right_band.2 < 120,
        "expected red header band on the right edge, got {right_band:?}"
    );
    let paper = pixel(70, 80);
    assert!(
        paper.0 > 200 && paper.1 > 200 && paper.2 > 200,
        "expected light paper beside the band, got {paper:?}"
    );
}

#[test]
fn applies_requested_rotation_on_top_of_intrinsic_rotation() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let rotated =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/rotated.pdf");
    let handle = engine
        .open(&DocumentSource::Path(rotated))
        .expect("rotated fixture opens");

    // Intrinsic 90° plus another 90° gives a 180° portrait display.
    let rendered = engine
        .render_page(
            handle,
            &RenderRequest {
                rotation: 90,
                ..RenderRequest::new(0, 300, 420)
            },
        )
        .expect("extra-rotated page renders");
    assert_eq!(rendered.width, 300);
    assert_eq!(rendered.height, 420);

    let pixel = |x: usize, y: usize| {
        let idx = (y * rendered.width as usize + x) * 4;
        (
            rendered.pixels[idx],
            rendered.pixels[idx + 1],
            rendered.pixels[idx + 2],
        )
    };
    // The page's red marker starts top-left after intrinsic rotation; a further
    // 90° clockwise turn moves it to the top-right.
    let top_right = pixel(290, 10);
    assert!(
        top_right.0 > 180 && top_right.1 < 80 && top_right.2 < 80,
        "expected red marker at top-right, got {top_right:?}"
    );
    let top_left = pixel(10, 10);
    assert!(
        top_left.0 > 180 && top_left.1 > 180 && top_left.2 > 180,
        "expected light paper at top-left, got {top_left:?}"
    );
}

#[test]
fn rejects_invalid_bytes_and_out_of_range_pages() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };

    let err = engine
        .open(&DocumentSource::Bytes {
            name: None,
            data: b"not a pdf".to_vec(),
        })
        .expect_err("invalid PDF rejected");
    assert!(matches!(
        err,
        PustakaError::InvalidSource(_) | PustakaError::DocumentOpen(_)
    ));

    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");
    let err = engine
        .render_page(handle, &RenderRequest::new(12, 32, 32))
        .expect_err("out-of-range page rejected");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 12,
            page_count: 12
        }
    );
}

#[test]
fn searches_fixture_text_and_returns_normalized_highlights() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");

    let options = SearchOptions::default();
    let matches = engine
        .search(handle, "pustaka", &options)
        .expect("search succeeds");
    // Every one of the 12 demo pages contains the "Pustaka Demo" title.
    assert_eq!(matches.len(), 12);
    for (index, found) in matches.iter().enumerate() {
        assert_eq!(found.page_index, index as u32);
        assert!(
            found.snippet.to_lowercase().contains("pustaka"),
            "snippet should mention the match: {:?}",
            found.snippet
        );
        assert!(
            !found.rects.is_empty(),
            "match should expose highlight rects"
        );
        for rect in &found.rects {
            assert!((0.0..=1.0).contains(&rect.x));
            assert!((0.0..=1.0).contains(&rect.y));
            assert!(rect.width > 0.0 && rect.width <= 1.0);
            assert!(rect.height > 0.0 && rect.height <= 1.0);
            assert!(rect.x + rect.width <= 1.0001);
            assert!(rect.y + rect.height <= 1.0001);
        }
    }

    let case_sensitive = SearchOptions {
        match_case: true,
        ..SearchOptions::default()
    };
    assert!(engine
        .search(handle, "pustaka", &case_sensitive)
        .expect("search succeeds")
        .is_empty());
    assert_eq!(
        engine
            .search(handle, "Pustaka", &case_sensitive)
            .expect("search succeeds")
            .len(),
        12
    );
}

#[test]
fn search_normalizes_highlights_for_rotated_pages() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let rotated =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/rotated_text.pdf");
    let handle = engine
        .open(&DocumentSource::Path(rotated))
        .expect("rotated text fixture opens");

    let info = engine.page_info(handle, 0).expect("page info");
    assert_eq!(info.rotation, 90);

    let matches = engine
        .search(handle, "Rotated Text", &SearchOptions::default())
        .expect("rotated search succeeds");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].page_index, 0);
    assert!(matches[0].snippet.contains("Rotated Text"));
    assert!(!matches[0].rects.is_empty());

    // PDF text is drawn near the bottom-left of the unrotated portrait page.
    // The intrinsic 90-degree clockwise rotation puts it near the top-left of
    // the displayed landscape page.
    let rect = matches[0].rects[0];
    assert!(rect.x < 0.25, "expected left side, got {rect:?}");
    assert!(rect.y < 0.30, "expected top side, got {rect:?}");
    assert!(rect.width > 0.0 && rect.height > 0.0);
    assert!(rect.x + rect.width <= 1.0);
    assert!(rect.y + rect.height <= 1.0);
    // Rotated horizontal text becomes a tall narrow highlight.
    assert!(
        rect.height > rect.width * 2.0,
        "expected tall rotated highlight, got {rect:?}"
    );
}

#[test]
fn search_supports_multiple_matches_whole_words_and_snippets() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");

    let matches = engine
        .search(handle, "Page 1 of 12", &SearchOptions::default())
        .expect("search succeeds");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].page_index, 0);
    assert!(
        matches[0].snippet.contains("Page 1 of 12"),
        "unexpected snippet: {:?}",
        matches[0].snippet
    );
    assert!(!matches[0].rects.is_empty());

    let matches = engine
        .search(handle, "native-first", &SearchOptions::default())
        .expect("search succeeds");
    assert_eq!(matches.len(), 12);
    assert!(
        matches[0].snippet.contains("native-first"),
        "unexpected snippet: {:?}",
        matches[0].snippet
    );

    let whole = SearchOptions {
        match_whole_word: true,
        ..SearchOptions::default()
    };
    assert!(engine
        .search(handle, "Pusta", &whole)
        .expect("search succeeds")
        .is_empty());
    assert_eq!(
        engine
            .search(handle, "Pustaka", &whole)
            .expect("search succeeds")
            .len(),
        12
    );

    assert!(engine
        .search(handle, "", &SearchOptions::default())
        .expect("empty query is a no-op")
        .is_empty());
    assert!(engine
        .search(handle, "   ", &SearchOptions::default())
        .expect("whitespace query is a no-op")
        .is_empty());
}

#[test]
fn extracts_page_text_with_normalized_character_rects() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");

    let text = engine.page_text(handle, 0).expect("page text extracts");
    assert!(!text.is_empty());
    let full = text.text();
    assert!(
        full.contains("Pustaka"),
        "expected title text in extracted page text: {full:?}"
    );

    let position = full.find("Pustaka").expect("title text present");
    let start = full[..position].chars().count();
    let range = pustaka_contract::TextRange::new(start, start + "Pustaka".len());
    assert_eq!(text.selection_text(range), "Pustaka");
    let rects = text.selection_rects(range);
    assert!(!rects.is_empty());
    for rect in rects {
        assert!(rect.x >= 0.0 && rect.y >= 0.0);
        assert!(rect.width > 0.0 && rect.height > 0.0);
        assert!(rect.x + rect.width <= 1.0001);
        assert!(rect.y + rect.height <= 1.0001);
    }
}

#[test]
fn page_text_character_rects_follow_intrinsic_rotation() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let rotated =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/rotated_text.pdf");
    let handle = engine
        .open(&DocumentSource::Path(rotated))
        .expect("rotated text fixture opens");

    let text = engine.page_text(handle, 0).expect("rotated text extracts");
    assert!(!text.is_empty());
    assert!(text.text().contains("Rotated Text"));

    let rects: Vec<_> = text
        .chars
        .iter()
        .filter(|item| item.rect.width > 0.0 && item.rect.height > 0.0)
        .map(|item| item.rect)
        .collect();
    assert!(!rects.is_empty());
    assert!(
        rects.iter().any(|rect| rect.x < 0.35 && rect.y < 0.35),
        "expected rotated text near top-left, got {rects:?}"
    );
    // Dragging across the page text lands on nearby characters.
    let caret = text.caret_index_at(0.15, 0.15);
    assert!(caret <= text.char_count());
}

#[test]
fn page_text_validates_handles_and_page_range() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let handle = engine
        .open(&DocumentSource::Path(fixture_path()))
        .expect("fixture opens");
    let err = engine
        .page_text(handle, 12)
        .expect_err("out-of-range page text rejected");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 12,
            page_count: 12
        }
    );
    engine.close(handle).expect("close succeeds");
    let err = engine
        .page_text(handle, 0)
        .expect_err("closed handle rejected");
    assert_eq!(err, PustakaError::DocumentNotFound(handle));
}

#[test]
fn extracts_page_link_annotations_with_rotation_normalization() {
    use pustaka_contract::LinkTarget;

    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let links = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/links.pdf");
    let handle = engine
        .open(&DocumentSource::Path(links))
        .expect("links fixture opens");

    let page0 = engine.page_links(handle, 0).expect("page 0 links");
    assert_eq!(page0.len(), 2, "expected external + internal links");
    assert!(page0.iter().any(|link| {
        matches!(&link.target, LinkTarget::Uri(uri) if uri == "https://example.com/pustaka")
    }));
    assert!(page0
        .iter()
        .any(|link| matches!(link.target, LinkTarget::Page(1))));
    for link in &page0 {
        assert!(link.rect.width > 0.0 && link.rect.height > 0.0);
        assert!(link.rect.x >= 0.0 && link.rect.y >= 0.0);
        assert!(link.rect.x + link.rect.width <= 1.0001);
        assert!(link.rect.y + link.rect.height <= 1.0001);
    }

    let page1 = engine.page_links(handle, 1).expect("page 1 links");
    assert_eq!(page1.len(), 1);
    assert!(matches!(page1[0].target, LinkTarget::Page(0)));

    // Page 3 is intrinsically rotated 90°: the unrotated source rect sits in
    // the upper half of the portrait page, which becomes the right side after
    // clockwise rotation (rotation-normalized coordinates).
    let page2 = engine.page_links(handle, 2).expect("page 2 links");
    assert_eq!(page2.len(), 1);
    assert!(matches!(
        &page2[0].target,
        LinkTarget::Uri(uri) if uri == "https://pustaka.example/docs"
    ));
    let rect = page2[0].rect;
    assert!(rect.x > 0.5, "rotated link should sit on right: {rect:?}");
    assert!(
        rect.height > rect.width,
        "rotated rect should be tall: {rect:?}"
    );

    let err = engine
        .page_links(handle, 3)
        .expect_err("out-of-range page rejected");
    assert_eq!(
        err,
        PustakaError::PageOutOfRange {
            page_index: 3,
            page_count: 3
        }
    );
}

#[test]
fn outline_includes_nested_entries_and_external_bookmark_links() {
    let Some(mut engine) = engine_or_skip() else {
        return;
    };
    let links = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures/links.pdf");
    let handle = engine
        .open(&DocumentSource::Path(links))
        .expect("links fixture opens");

    let outline = engine.outline(handle).expect("outline");
    assert_eq!(outline.len(), 3);
    assert_eq!(outline[0].title, "Chapter 1");
    assert_eq!(outline[0].page_index, Some(0));
    assert_eq!(outline[0].url, None);
    assert_eq!(outline[1].title, "Chapter 2");
    assert_eq!(outline[1].page_index, Some(1));
    assert_eq!(outline[1].children.len(), 1);
    assert_eq!(outline[1].children[0].title, "Section 2.1");
    assert_eq!(outline[1].children[0].page_index, Some(2));
    assert_eq!(outline[2].title, "Website");
    assert_eq!(outline[2].page_index, None);
    assert_eq!(
        outline[2].url.as_deref(),
        Some("https://example.com/bookmark")
    );
}
