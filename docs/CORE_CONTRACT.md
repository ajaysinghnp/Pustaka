# Core Contract (Draft)

This is the **logical contract** all Pustaka targets must follow. It is the guardrail that prevents desktop/mobile/web implementations from drifting apart.

> Phase 1: define and implement the desktop binding. Mobile/web bindings are added later but must conform to this contract.

## Design rule

- **One contract, per-target bindings.**
- Default implementation strategy: one portable core (`core/engine/`) exposed through target bindings.
- If a target needs a dedicated core implementation, it is allowed **only** behind this same contract and must pass the same conformance tests.

## Core responsibilities

The core owns PDF/document logic and reader state. It does not own OS UI.

## API surface (logical)

### 1. Document lifecycle
- `open_document(source: FilePath | Bytes | StreamRef) -> DocumentHandle`
- `close_document(handle)`
- `get_document_info(handle) -> DocumentInfo`

`DocumentInfo` (minimum):
- `page_count`
- `title?`
- `author?`
- `outline_available`
- `metadata` (raw map optional)

### 2. Page & outline
- `get_page_info(handle, page_index) -> PageInfo` (`width`, `height`, rotation)
  - `width`/`height` are unrotated PDF points; `rotation` is the intrinsic page
    rotation (0/90/180/270). Displayed aspect ratio applies `rotation` (see
    `PageInfo::aspect_ratio` in `core/contracts`). Use
    `PageInfo::aspect_ratio_with_extra_rotation(degrees)` when shell-side
    per-page rotation is also applied.
- `get_outline(handle) -> OutlineItem[]`
  - `OutlineItem { title, page_index?, url?, children }`: internal entries jump to
    `page_index`; external bookmark entries carry a `url` for the platform shell.
- `get_page_links(handle, page_index) -> PageLink[]`
  - `PageLink { rect: NormalizedRect, target: LinkTarget }`: clickable link
    annotations with display-normalized rectangles (intrinsic page rotation
    applied, before shell-side extra rotation).
  - `LinkTarget` is `Page(page_index)` for in-document jumps or `Uri(string)`
    for external hyperlinks. Unsupported actions (launch, remote/embedded
    destinations) are ignored.
- `get_page_label(handle, page_index) -> string?` (if PDF has labels)

### 3. Rendering
- `render_page(handle, request: RenderRequest) -> RenderedPage`
- `prefetch_pages(handle, requests[])`
- `clear_cache(handle, policy?)`

`RenderRequest`:
- `page_index`
- `target_width` / `target_height` (or scale)
- `fit` mode
- `rotation` (additional clockwise rotation on top of intrinsic page rotation)
- `quality`/`dpr` hint

`RenderedPage`:
- `page_index`
- `width`, `height`
- `pixel_format` (e.g. RGBA8)
- `buffer` / handle
- `scale`
- `generation`/cache key

### 4. Reader state / navigation
- `create_session(handle, options) -> SessionHandle`
- `destroy_session(session)`
- `get_session_state(session) -> ReaderState`
- `dispatch(session, action) -> ReaderState`

Actions (initial):
- `NextPage`, `PrevPage`, `GoToPage(index)`
- `SetViewMode(Single|SpreadAuto|SpreadDouble)`
- `SetZoom(Percent|FitWidth|FitPage|ActualSize)`
- `SetRotation` (document-level view rotation)
- `RotatePage { page_index, clockwise }` (rotates one page by ±90° and stores
  the extra clockwise rotation per page)
- `SetPdfCoverPages(enabled)` (treats the first and last PDF pages as physical
  front/back covers; disabled by default)
- `ToggleFullscreen` (shell-owned but state may be tracked)

`ReaderState`:
- `current_page`
- `page_count`
- `view_mode`
- `spread` (whether the current layout shows two pages)
- `at_front_cover` / `at_back_cover` (cover states; no PDF page is visible in
  `visible_pages`)
- `cover_pages_from_pdf` (whether the first/last PDF pages are acting as the
  physical covers; short documents with fewer than two pages keep synthetic
  covers)
- `front_cover_page` / `back_cover_page` (PDF page indices rendered on the
  hardcovers when `cover_pages_from_pdf` is on; `None` otherwise)
- `visible_pages[]` (current visible interior pages; empty while on a cover;
  first/last PDF pages are excluded when `cover_pages_from_pdf` is on)
- `visible_page_rotations[]` (extra clockwise degrees per visible page, aligned
  with `visible_pages`; empty while on a cover)
- `zoom`
- `rotation` (document-level view rotation)
- `can_next/can_prev`

### 5. Search (Phase 1.x — desktop implementation)
- `search(handle, query, options: SearchOptions) -> SearchMatch[]`
- `SearchOptions`: `match_case: bool`, `match_whole_word: bool`
- `SearchMatch`:
  - `page_index` (zero-based interior PDF page index)
  - `snippet` (page text around the matched occurrence, ellipsized)
  - `rects: NormalizedRect[]` (display highlight boxes for the match)
- `NormalizedRect`: `x`, `y`, `width`, `height` in `[0, 1]` top-left
  coordinates after applying the page's intrinsic rotation (same orientation as
  the rendered display page), so shells can overlay highlights without knowing
  PDF coordinate spaces. Shells that apply extra per-page rotation transform
  rects with `NormalizedRect::rotated_clockwise(degrees)`.
- Empty or whitespace-only queries return an empty list. Real engine failures
  surface as `PustakaError::SearchFailed`. The in-memory demo backend validates
  the document handle and returns no matches.

### Shell persistence note
Reading positions and page annotations (text highlights, page comments,
freehand strokes, and free text boxes) are platform-shell data, not core
document state. Desktop stores them in the app data directory keyed by
canonical document path (and a stable key for the bundled demo): reading
positions in `reading-positions.txt`, highlights in `highlights.txt`,
comments in `comments.txt`, freehand ink strokes in `strokes.txt`, and free
text annotations in `text-annotations.txt`. It restores a position through
`GoToPage` (plus `NextPage` for the back cover). Window position/size, sound,
compact-pane, flip-speed, cover-page, and workspace preferences live in
`preferences.txt` because they are app settings, not document data. Opening
external hyperlinks is a platform-shell concern: desktop routes only validated
`http`, `https`, and `mailto` URIs to the OS default handler and never runs
PDF `Launch` actions. Mobile/web shells should follow the same contract
semantics.

### 6. Page text, selection & highlights (Phase 1.x — desktop implementation)
- `page_text(handle, page_index) -> PageText`
- `PageText`: ordered `chars: PageTextChar[]`
  - `PageTextChar { ch: char, rect: NormalizedRect }` — `rect` is the character
    bounding box in display-normalized top-left coordinates after the page's
    intrinsic rotation (before shell-side extra per-page rotation). Zero-area
    rects mark control characters such as line breaks.
  - `PageText::text()` returns the full page text with normalized `\n` line
    endings.
  - `PageText::selection_text(TextRange)` returns plain text for a half-open
    character range.
  - `PageText::selection_rects(TextRange)` returns merged line-like normalized
    highlight/selection rectangles.
  - `PageText::caret_index_at(x, y)` maps a normalized point to the nearest
    character insertion index for drag selection.
- `TextRange { start, end }` — half-open character indices on one page.
- `HighlightColor` (`yellow`, `green`, `pink`) and
  `TextHighlight { page_index, range, color }` — persisted annotation contract
  type; shells own annotation storage and re-derive geometry from `page_text`
  so highlights stay aligned with rotation/extraction updates.
- Empty pages/extraction failures surface as `PustakaError::TextExtractionFailed`
  (demo/empty pages return an empty `PageText`). Shells rotate normalized
  selection/highlight rects with `NormalizedRect::rotated_clockwise` to match
  extra per-page rotation.
- `CommentId` (`u64`) and `PageComment { id, page_index, x, y, text }` —
  persisted page annotation contract type. `(x, y)` is a normalized top-left
  anchor in intrinsic page space (before shell-side extra rotation); shells
  rotate the anchor for display and own per-document comment storage.
- Freehand and free-text overlay contract types (shell-persisted, PDF remains
  read-only):
  - `NormalizedPoint { x, y }` — a point in intrinsic display-normalized
    `[0, 1]` page coordinates with `rotated_clockwise(degrees)` rotation helper.
  - `InkColor` (`ink`, `red`, `blue`, `green`) — shared annotation ink/text
    color with string keys for persistence.
  - `PageStroke { page_index, color, width, points }` — a freehand stroke where
    `width` is a fraction of displayed page width and points are
    `NormalizedPoint`s in intrinsic page space; shell overlays rotate points for
    display and draw above the PDF page.
  - `TextAnnotationId` (`u64`) and
    `PageTextAnnotation { id, page_index, x, y, text, color, size }` — a free
    text box anchored at top-left `(x, y)` in intrinsic page space; `size` is
    the font height as a fraction of page height.

### 7. Events
- `document_loaded`
- `state_changed`
- `page_rendered`
- `render_progress`
- `error`

## Target bindings

| Target | Binding style | Notes |
|---|---|---|
| Desktop (Phase 1) | Native Rust crate API | Direct use by Slint/Rust app |
| Android (Phase 2) | C FFI + JNI/Kotlin wrapper | Stable ABI |
| iOS (Phase 2) | C FFI + Swift wrapper | Stable ABI |
| Web (Phase 3) | WASM exports + TS wrapper | Buffer/typed-array friendly |

## Conformance requirements

A target implementation/binding is acceptable when:
- It implements the required contract surface for its phase.
- It passes shared contract tests/fixtures.
- It uses the same page indexing and state semantics.
- Errors are mapped consistently.

## Non-goals in core

- No UI widgets.
- No file picker dialogs.
- No platform-specific storage paths.
- No direct network/cloud sync.
