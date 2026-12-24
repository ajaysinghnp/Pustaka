# Decisions (ADR log)

Status values: `proposed`, `accepted`, `superseded`.

## D-001 — Desktop stack (Phase 1)

- **Status:** accepted
- **Date:** 2026-12-18
- **Context:** We need a native-feeling, installable desktop app for Windows/macOS/Linux from the same codebase. Electron was considered earlier but is not preferred. The app must render PDFs and provide a smooth flipbook reading UX.
- **Decision:** Use **Rust** for the portable core + **Slint** for the desktop UI shell.
  - Core: Rust library crate (`core/`) exposing a stable API.
  - PDF engine: PDFium (or another engine behind a trait) for rendering/parsing.
  - Desktop shell: Slint app (`apps/desktop/`) calling core directly.
  - Platform adapters: Rust modules (`platform/desktop/`) for dialogs, persistence, OS integration.
- **Why:**
  - Native compiled binaries, no Electron/webview runtime.
  - One language for core + desktop shell reduces glue.
  - Cross-platform desktop support (Win/macOS/Linux).
  - Core can later be exposed via C FFI (mobile) and WASM (web).
- **Alternatives considered:**
  - **Electron** — rejected (not native-first; heavy runtime).
  - **Tauri** — better than Electron but still webview-centric; rejected for "more native" goal.
  - **Qt/QML (C++/Python)** — strong option, but heavier licensing/tooling complexity; fallback if Slint blocks.
  - **Flutter desktop** — viable cross-platform UI, but Dart/native-PDF integration adds bridge complexity; fallback.
  - **.NET MAUI/Avalonia** — possible, but cross-platform/Linux/mobile story and tooling fit less certain.
- **Consequences / validation tasks:**
  - Validate PDFium build/licensing/bundling per OS before first release.
  - Validate Slint for custom page-flip animation (image/canvas composition or custom render path). If limiting, keep core unchanged and swap shell.
  - Pin minimum supported OS versions during scaffolding.

## D-002 — Core boundary and API strategy

- **Status:** accepted
- **Date:** 2026-12-18
- **Context:** The project must support desktop now, mobile and web later. A monolith will be hard to maintain. The user requested dedicated cores/interfaces per target.
- **Decision:** Build **one portable core implementation** behind a **stable core contract**; create **per-target bindings/adapters** (not separate divergent core implementations by default).
  - `core/contracts/` defines the logical API and data types.
  - `core/engine/` implements the contract in portable Rust.
  - `platform/*` implements OS services.
  - Bindings expose the same contract per target: native Rust API (desktop), C FFI/JNI/Swift (mobile later), WASM (web later).
- **Why:**
  - One core avoids behavior drift and duplicate PDF bugs.
  - Contract/bindings still give each target a clean, dedicated interface.
  - Platform-specific code stays in adapters/shells, not in PDF logic.
- **Alternatives considered:**
  - **Separate core per target (default)** — rejected as default (high drift/maintenance cost). Allowed only for a hard platform constraint, behind the same contract and conformance tests.
  - **Shared everything including UI** — rejected (creates monolith; platform UX differs).
- **Consequences:**
  - Contract tests become critical.
  - Core must not leak platform/UI types.
  - FFI/WASM packaging is deferred until Phase 2/3.

## D-003 — Rendering and page-flip approach

- **Status:** accepted
- **Date:** 2026-12-18
- **Context:** The reference experience requires realistic page flipping. PDF rendering is expensive; animation must stay smooth.
- **Decision:** **Render PDF pages to images/bitmaps in core (or core-managed engine), animate page turns in the UI layer using pre-rendered images.**
  - Core provides page bitmaps at requested scale/quality.
  - Shell caches current/neighbor pages.
  - Flip animation interpolates transforms/curl over page images; no PDF re-render per animation frame.
- **Why:**
  - Separates expensive rendering from 60fps animation.
  - Works across GPU/software backends.
  - Keeps PDF engine concerns out of UI animation code.
- **Alternatives considered:**
  - **Re-render during animation** — rejected (too expensive/janky).
  - **Full 3D engine/WebGL everywhere** — overkill for desktop MVP; may be used later for web.
- **Consequences:**
  - Need cache limits and prefetch strategy.
  - Need to define image buffer format in contract.

## D-004 — Scope for Phase 1 MVP

- **Status:** accepted
- **Date:** 2026-12-18
- **Context:** The full DearFlip-like feature set is broad. We need a shippable desktop baseline.
- **Decision:** Phase 1 MVP includes: open local PDF, single/spread view, page flip animation, next/prev/jump navigation, thumbnails, TOC (if present), zoom/fit, fullscreen, resize, keyboard/mouse controls, basic metadata/status. Defer search, annotations, cloud, print polish, and advanced effects to Phase 1.x/2 unless trivial.
- **Why:** Delivers the core reading experience quickly while validating architecture.
- **Consequences:** Requirements doc marks MVP vs later items clearly.

## D-005 — Licensing and distribution

- **Status:** proposed
- **Date:** 2026-12-18
- **Context:** Project is intended as open-source; dependencies must be compatible.
- **Decision (proposed):** Use permissive-license dependencies where possible (MIT/Apache-2.0/BSD). Confirm PDFium/Slint licensing before coding. Choose project license before first public release.
- **Consequences:** Dependency review is required during setup.

## D-006 — Synthetic hardcovers and interior PDF pagination

- **Status:** accepted
- **Date:** 2026-12-19 (revised 2026-12-20)
- **Context:** DearFlip-style reading starts and ends like a physical hardcover book. Treating the first/last PDF page as the cover art hides real document content and makes the cover look like a printed page. The cover should instead be a book object built from document metadata, with every PDF page available inside.
- **Decision:** Keep cover-aware pagination in the portable `ReaderSession` using explicit positions: `FrontCover`, `Page(index)`, `BackCover`.
  - Synthetic covers own no PDF page. `visible_pages` is empty on a cover; `at_front_cover`/`at_back_cover` identify the state.
  - Spread sequence is `FrontCover -> [0,1] -> [2,3] -> ... -> BackCover`; an odd page count ends with the single interior page `[N-1]` before the back cover.
  - Single-page sequence is `FrontCover -> 0 -> 1 -> ... -> N-1 -> BackCover`.
  - `NextPage` opens the front cover, advances interior pages, then closes onto the back cover. `PrevPage` reverses that order. `GoToPage` clamps and aligns to interior content and never lands on a cover.
  - `can_next` is true on any content state (the next turn reaches the back cover) and false on the back cover. `can_prev` is true on content and on the back cover, and false on the front cover.
  - Cover artwork is generated by the shell from `DocumentInfo` metadata: title, author, and page count, with a path-stem fallback title.
  - The desktop shell uses one fixed single-page unit width. Cover open/close transitions animate a `geometry-factor` between one and two page units in spread mode, with the spine centered for spreads and mirrored to the right for the closed back cover. Single-page mode turns the synthetic cover over a static interior page.
  - Cover transitions are rigid planes rotating about the binding hinge, not width-clipped images: the full metadata cover/back (or turning page) is foreshortened around the spine with a slight perspective height/scale change, moving edge thickness, hinge shading, and cast shadow. Resting hardcover hover cues swing the whole rigid board plane around the spine and reveal the actual first or last interior page underneath.
  - Hover affordances on open spreads cover all four corners and both outer side edges; resting covers hide stack strips.
- **Consequences:**
  - Other shells can reuse the same pagination semantics but implement cover artwork and geometry with their own renderer.
  - Two-page documents show both pages inside the hardcover; every document can close onto the synthetic back cover.
  - This supersedes the earlier implicit page-0/page-last cover semantics.

## D-007 — Page-turn sound playback

- **Status:** accepted
- **Date:** 2026-12-19 (revised 2026-12-20)
- **Context:** Page-turn sound is a requested flipbook UX detail. It must not stall page turns, must work across desktop OSes, and must degrade cleanly on machines without an audio output device. The original single synthesized swish felt mechanical on every flip; recorded paper foley with several variants sounds more natural and avoids repetition fatigue.
- **Decision:** Embed five short page-turn foley clips (`page-turn-1.wav`..`page-turn-5.wav`, mono 44.1 kHz 16-bit PCM WAV, ~260 KB total) in `shared/assets/sounds/` and play them through `rodio`/`cpal` inside the `platform/desktop` adapter behind `PageTurnSound`.
  - Each trigger picks a random clip, never repeating the immediately previous pick, so consecutive turns vary naturally.
  - Playback runs on a dedicated audio worker thread; the UI only sends a non-blocking trigger when a flip actually starts.
  - Triggers coalesce and audio-device/decoder failures are ignored so the reader keeps working silently.
  - The shell exposes a **Sound/Muted** toolbar toggle and `M` shortcut; the choice is saved via `Preferences` in the app data directory (enabled by default).
- **Why:**
  - No UI frame stalls or per-OS shell commands.
  - Recorded paper foley (Pixabay Content License; sources, edits, and license are recorded in `shared/assets/sounds/README.md`) sounds more natural than the earlier procedural noise swish.
  - Small trimmed mono WAVs keep asset size modest while randomized variants break the single-sample loop.
  - Toggle is discoverable and persistent.
- **Alternatives considered:**
  - **Keep the single procedural swish** — rejected (same sound on every turn felt repetitive and synthetic).
  - **Play via OS commands (`afplay`, PowerShell, `aplay`)** — rejected (inconsistent availability, latency, process spawning).
  - **No runtime audio dependency** — rejected (per-OS native audio bindings would add more custom unsafe code than reusing `cpal`).
- **Consequences:**
  - Linux builds need ALSA development headers (`libasound2-dev`/`alsa-lib-devel`); runtime needs an ALSA/PulseAudio output.
  - Audio assets carry third-party license/provenance; attribution and source links stay in `shared/assets/sounds/README.md`.
  - Volume control and alternate sound themes remain future polish.
## D-008 — Native desktop menu bar

- **Status:** accepted
- **Date:** 2026-12-19
- **Context:** Desktop readers expect discoverable application menus in addition to toolbar and keyboard shortcuts. Windows, macOS, and Linux have different menu conventions and native menu APIs.
- **Decision:** Declare a single Slint `MenuBar` in `apps/desktop/ui/main.slint` with **File** (Open PDF, Quit), **View** (Zoom In/Out, Actual Size, Fullscreen, Page-Turn Sound), and **Go** (First/Previous/Next/Last Page) menus wired to the existing shell callbacks.
  - Slint uses native menus via `muda` where the backend supports it (including the macOS menu bar, with Slint's default app menu), and its renderer fallback elsewhere.
  - Cross-platform menu shortcuts (`Control+O`, `Control+Q`) map to Command on macOS; existing direct-key shortcuts (`M`, `F11`, arrows, etc.) remain owned by the root key handler.
  - Quit invokes `slint::quit_event_loop()` through a shell callback.
- **Why:**
  - Reuses the existing shell callbacks and Slint backend without adding a menu dependency to core or platform adapters.
  - Avoids duplicating command logic between toolbar, keyboard, and menus.
  - Keeps menu behavior adaptable per OS later if needed.
- **Alternatives considered:**
  - **Custom HTML/webview menus** — rejected (conflicts with native-first goal).
  - **Per-OS custom menu integration in `platform/desktop`** — deferred; Slint already wraps native menu support for Phase 1.
- **Consequences:**
  - Menus, toolbar, and keyboard shortcuts must stay in sync when commands are added.
  - Platform-specific menu ordering/roles can be refined later once packaging is in place.


## D-009 — Welcome/home page with tools and recent documents

- **Status:** accepted
- **Date:** 2026-12-19
- **Context:** Launching straight into a demo PDF hides the product's broader PDF-tool direction and gives no home for recent files. The app needs an initial screen that can later host additional tools without restructuring the reader.
- **Decision:** Start the desktop shell on a welcome page with no document open.
  - The UI exposes `welcome`, a `RecentDocument` model, and `open-recent(index)` / `home-clicked()` callbacks.
  - The Tools panel lists Flipbook Reader as enabled (triggers **Open PDF**) and Merge/Split/Compress as disabled "Soon" placeholders meant to load their own separate pages later.
  - The Recent documents panel always lists the embedded sample (`shared/fixtures/demo.pdf`) first as `WelcomeTarget::Demo`, followed by up to four saved recent paths. Clicking a row opens that source; opening any saved file refreshes the recents stored through `RecentFiles`.
  - **File > Home** closes the current document and returns to the welcome page.
- **Why:**
  - Makes the sample PDF one click away while establishing a scalable tool-launcher home.
  - Keeps the portable core unchanged; recents mapping lives in the desktop shell.
- **Consequences:**
  - Startup no longer auto-opens the demo; tests/visual checks that expect a document must open via the recents callback or File > Open.
  - Future tools can add their own pages and entries to the Tools panel.

## D-010 — Separate closed hardcover shell layer

- **Status:** accepted
- **Date:** 2026-12-19
- **Context:** Closed hardcover hover previously animated a printed page image inside a static outer shell, so the hardcover did not feel like one rigid physical board lifting off the pages. The cover also used real PDF pages as artwork, which hid the first/last page from the reading sequence.
- **Decision:** Render closed front/back covers as synthetic metadata boards in two stacked layers inside the page stage:
  - A bottom inside page block (the first interior page for the front cover, the last interior page for the back cover) with paper-edge hints sits under the cover footprint.
  - A dedicated `ClosedHardcover` component renders the rigid board itself — leather base, borders/tooling, spine strip/bands, board-edge thickness strip, sheen, and drop shadow. A reusable `CoverPlate` stamps the document title, author, page count, and Pustaka branding. The full board plane is transformed around its spine hinge (horizontal foreshortening `cos(angle)` plus a slight vertical perspective scale) as it lifts on hover (`closed-lift` animated over ~200 ms), with the free-edge thickness and shading changing with the angle.
  - The base shell is hidden in `closed-single`; open spreads and cover-opening/closing turn sheets reuse `CoverPlate` for the full cover planes instead of page images.
  - Closed synthetic covers render in both spread and single-page layouts. Single-page cover turns move only the rigid cover plane over the static interior page, avoiding duplicated page imagery. Spread and single-page cover turns anchor the plane at the spine and foreshorten its full artwork around that hinge, with a visible edge-on board cross-section at the midpoint.
- **Why:**
  - Hover animation moves the actual shell rather than a page inside it, matching a physical hardcover.
  - Separating "inside pages" from the cover shell keeps the first and last PDF pages available as real interior content.
- **Consequences:**
  - Closed-cover art is composed as one full-size board plane that rotates around the spine; new cover chrome must live in `ClosedHardcover`/`CoverPlate`.
  - Cover-open/close turn sheets remain rigid-plane transitions and must stay visually continuous with the closed shell footprint.
  - Cover artwork foreshortens with the turning plane (rather than being clipped at a fixed size), preserving the rigid-plane rotation illusion; the binding hinge stays anchored and the free edge carries visible board thickness.

## D-011 — Document-wide text search and result highlights

- **Status:** accepted
- **Date:** 2026-12-21
- **Context:** `docs/UX_REFERENCE.md` lists text search with result highlights/navigation as a Phase 1.x should-have, and the core contract had only a placeholder search signature. The shell needs page jumps, snippets/counts, and visible match highlighting without leaking PDF coordinate systems into UI code.
- **Decision:** Extend the core contract with `SearchOptions { match_case, match_whole_word }`, `NormalizedRect { x, y, width, height }`, and `SearchMatch { page_index, snippet, rects }` plus `DocumentEngine::search(handle, query, &options)`.
  - The PDFium backend searches page text via `PdfPage::text()` / `PdfPageText::search`, builds snippets from each match's character range, and converts text segment bounds (bottom-left PDF points) into display-normalized top-left rectangles, including 90/180/270 intrinsic rotation handling.
  - Empty/whitespace queries return an empty list; demo backend returns no matches after validating the handle; engine failures map to `PustakaError::SearchFailed`.
  - The desktop shell adds a right-side search drawer (`Ctrl/Cmd+F`, toolbar **Find**, **Edit** menu) with live query, match-case/whole-word toggles, match summary count, previous/next (`F3`, `Shift+F3`, `Ctrl/Cmd+G`), clickable snippet rows, and `Esc`/close handling. Navigating results jumps directly to the target page and cancels any active flip.
  - Visible pages render normalized highlight overlays in the book stage (stronger active match, lighter other matches); overlays hide during flips and synthetic covers. Search state resets on opening, closing, or returning home.
- **Why:**
  - Keeps PDF text search and coordinate normalization in portable core where mobile/web can reuse it.
  - Normalized rects let any shell draw highlights at its own page scale.
  - Anchoring snippets to each match occurrence prevents every page result showing the first hit.
- **Alternatives considered:**
  - **Shell-side PDF text extraction** — rejected (duplicates PDF logic outside core).
  - **Raw PDF point rects in the contract** — rejected (forces every shell to reimplement rotation and origin conversion).
  - **Jump only on Next/Enter** — partially kept: typing selects/highlights the first match without turning the page; explicitly pressing Next/Enter or clicking a result jumps.
- **Consequences:**
  - Search runs synchronously per query edit against the engine; very large documents may later need debouncing/background indexing.
  - Highlight geometry depends on PDFium segment bounds; complex multi-span matches emit multiple rectangles.

## D-012 — Grouped toolbar, About/shortcuts dialog, and Up/Down zoom keys

- **Status:** accepted
- **Date:** 2026-12-21
- **Context:** The desktop toolbar had grown into a flat row of individual controls, discoverability of version/license/shortcuts was limited, and vertical arrow keys were unused while Left/Right already navigated pages.
- **Decision:** Modernize desktop chrome while preserving existing commands and dock positions.
  - Group toolbar controls into compact `ToolGroup` pills (primary actions, page navigation, zoom, view/window) with icon-only buttons and hover tooltips naming each action/shortcut, plus a compact-width mode; keep top/left/right/bottom/floating dock placements and all existing callbacks.
  - Extend the native menu bar (D-008) with **Edit** (Find in Document, Find Next/Previous, Close Search) and **Help** (Keyboard Shortcuts, About Pustaka), plus search/zoom/shortcut entries in existing menus.
  - Add an **About** dialog accessible from the toolbar, welcome page, and Help menu showing app name, version (`CARGO_PKG_VERSION`), license (`MIT OR Apache-2.0` workspace metadata), repository, credits, and a keyboard shortcut reference.
  - Map `UpArrow` to zoom in and `DownArrow` to zoom out in the root key handler and while the search field is focused; preserve Left/Right/PageUp/PageDown/Space/Home/End navigation and existing zoom/fullscreen/sound shortcuts.
- **Why:**
  - Grouping makes the toolbar easier to scan on narrow and wide windows without changing the underlying reader actions.
  - About/shortcuts in shell chrome surfaces product information and keyboard discoverability.
  - Vertical arrows are intuitive zoom controls next to `+`/`-`, leaving horizontal arrows for page turning.
- **Alternatives considered:**
  - **Icon-only toolbar** — deferred until a cross-platform icon set/tooltip pass exists.
  - **External About link only** — rejected; native Help/About is expected in desktop apps.
  - **Up/Down page navigation** — rejected because Left/Right/PageUp/PageDown already cover page navigation.
- **Consequences:**
  - New commands must be added consistently to menus, toolbar, and shortcuts.
  - Toolbar width scales with a compact breakpoint; further controls may need overflow/secondary menus.

## D-013 — Default left vertical toolbar dock

- **Status:** accepted
- **Date:** 2026-12-21
- **Context:** The toolbar defaulted to a top horizontal bar, which costs vertical reading space and shrinks the default book scale. Left and right vertical docks both leave the same stage width, so they preserve more height for the spread.
- **Decision:** Default `toolbar-position` to the left vertical dock (`1`). Keep top/right/bottom/floating placements in the picker, and size the floating toolbar (`716px` compact / `744px` normal) to fit the added rotation controls.
- **Why:**
  - A vertical dock uses the window's extra horizontal room instead of taking height away from the book.
  - Left matches conventional reader/sidebar placement and leaves the right edge clear for the search drawer.
- **Alternatives considered:**
  - **Right vertical default** — same stage size, but competes with the right-side search drawer and feels less standard for a library/reader rail.
  - **Top horizontal default** — familiar, but reduces default book scale.
- **Consequences:**
  - The vertical toolbar must fit its grouped controls at the minimum window height; new tools should be added to existing groups or the dock layout revisited.

## D-014 — Per-page rotation and paper-white leftover page

- **Status:** accepted
- **Date:** 2026-12-21
- **Context:** Readers need to fix individual sideways/upside-down PDF pages without rotating the whole document. Spread mode also places an odd final page beside a synthetic blank half; that half previously exposed the stage's dark background instead of looking like paper.
- **Decision:** Store extra clockwise rotation per page in the portable session.
  - Extend the contract with `ReaderAction::RotatePage { page_index, clockwise }`, `ReaderState::visible_page_rotations` (aligned with `visible_pages`), `PageInfo::aspect_ratio_with_extra_rotation`, and `NormalizedRect::rotated_clockwise`.
  - The desktop shell applies rotate left/right to every currently visible page (both pages in a spread), renders through `RenderRequest.rotation`, keys the page cache by `(page_index, rotation)`, and computes per-side spread aspects (`book-aspect` + `right-book-aspect`). Search highlight rectangles are rotated with the page.
  - PDFium uses a fixed-size render config with combined rotation so output dimensions match the requested rotated display aspect.
  - Toolbar buttons, **View** menu entries, and `Ctrl/Cmd+[` / `Ctrl/Cmd+]` expose rotation; rotation is disabled while flipping or on synthetic covers.
  - The page-content background is paper white so an unmatched final spread half reads as a blank paper page matching the adjacent PDF page.
- **Why:**
  - Rotation is document state, not shell chrome, so mobile/web shells can reuse the same action and state.
  - Rotating each visible page keeps a spread's pages uniformly shaped for the common case while still allowing mixed orientations to lay out with independent left/right widths.
  - Paper white matches typical PDF page backgrounds and avoids a dark rectangle at the end of odd-page books.
- **Alternatives considered:**
  - **Global view rotation only** — rejected; does not fix a single sideways scanned page.
  - **Render without caching rotation in the key** — rejected; stale unrotated images would be served after rotation.
- **Consequences:**
  - Search highlight coordinates must be transformed by each page's extra rotation; new overlays must do the same.
  - The cache can hold up to four rotated variants per page within its existing count/byte limits.

## D-015 — Hold-Space hand panning while zoomed

- **Status:** accepted
- **Date:** 2026-12-21
- **Context:** Zooming in crops the book behind the stage; the reader had no way to reach off-screen areas with the mouse. Space already meant "next page" when not zoomed.
- **Decision:** When zoomed (`zoom > 1.0`) on an open document, pressing and holding Space switches the stage to a grab hand; dragging pans the book, with the grabbing cursor while dragging. Releasing Space returns to normal input and resets the cursor. The pan offset is clamped to the scaled book bounds and resets on zoom or page change. While not zoomed, Space keeps its existing next-page behavior (without key-repeat double turns).
  - A stage-level `TouchArea` is enabled only in pan mode, so page-edge/corner turn zones and normal clicks are unaffected otherwise.
  - The offset is presented as `pan-x`/`pan-y` applied to the book position in the Slint shell; it is view chrome, not core session state.
- **Why:**
  - Holding Space is the standard desktop hand-tool gesture and avoids conflicting with existing Space page turns when fit-to-page.
  - Keeping panning in the shell avoids polluting the portable session contract with pixel offsets that differ per viewport.
- **Consequences:**
  - While zoomed, Space no longer turns to the next page; users navigate with arrows/PageDown/buttons or zoom back to fit.
  - Keyboard focus must remain on the root focus scope for Space press/release to be observed; modal/dialog states suppress pan mode, and losing focus cancels it so the hand cursor cannot stick.

## D-016 — Sanskrit naming origin and PDF tool template catalog

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Product naming copy described Pustaka only as Indonesian, while the name is inherently inspired by Sanskrit (*pustaka* = book/library, also used in Indonesian). The welcome tools panel only exposed Merge/Split/Compress and could not preview the broader tool surface requested for later phases.
- **Decision:**
  - Update README/desktop docs, About/welcome copy, and requirements/UX references to describe the Sanskrit origin accurately without dropping the Indonesian use.
  - Drive the welcome Tools panel from a `TOOL_CATALOG` in the shell: Flipbook Reader is Ready and opens the file picker; Merge, Split, Compress, OCR/Scan, Organize Pages, Convert PDF, Extract Text, Print, Protect/Unlock, Sign & Fill, Redact, Add Watermark, and Page Numbers are Soon placeholders.
  - Clicking a Soon tool opens a generated template page showing category, description, planned capabilities, a placeholder notice, Back, and Open PDF actions. No placeholder pretends to perform PDF editing.
- **Why:**
  - Accurate origin wording matches the user's naming intent.
  - Template pages make future tool destinations concrete without speculative backend work or extra dependencies.
  - A single catalog keeps cards and placeholder pages in sync.
- **Alternatives considered:**
  - **Disabled tool cards only** — rejected; no template pages or planned-capability detail.
  - **Scaffold separate tool apps now** — rejected for Phase 1; violates no speculative platform/core code.
- **Consequences:**
  - New tools should be added to `TOOL_CATALOG` first and then promoted from `ready: false` when implemented.

## D-017 — Persisted reading positions and text highlights

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Reopening a PDF previously always started on the synthetic front cover, losing the reader's place. Text highlights also need per-document persistence across restarts without mixing UI state into the portable session.
- **Decision:**
  - Add desktop platform stores `ReadingPositions` (`reading-positions.txt`) and `HighlightStore` (`highlights.txt`) in the app data directory, keyed by canonical document path (and a stable key for the bundled demo). Lines are tab-separated, deduplicated, capped, and tolerant of malformed entries.
  - `ReadingPosition` records front cover, an interior page index (or spread start), or back cover. The shell saves the stable session position after navigation/refresh, before closing, on quit, and at app exit; reopening restores via `GoToPage` (plus `NextPage` for the back cover) and reports the resumed location.
  - Highlights persist page index, character range (`TextRange`), and `HighlightColor`; geometry is re-derived from core page text at render time so highlights follow extraction/rotation.
- **Why:**
  - Keeps persistence in the platform adapter (`platform/desktop`) instead of polluting core session state or preferences.
  - Character-range highlights are rotation-independent and portable to future shells.
- **Alternatives considered:**
  - **Store positions in `preferences.txt`** — rejected; document-keyed data is append/update-heavy and separate from user settings.
  - **Store pixel rectangles** — rejected; breaks on zoom, rotation, and text re-extraction.
- **Consequences:**
  - Files can grow to bounded document/annotation caps; pruning entry order is most-recently-updated first.
  - Highlights are per-device local annotations only (no PDF write-back or sync).

## D-018 — Portable page text geometry, selection/copy, and text highlighting

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Text selection/copy and highlighting require character-level geometry from PDFium while keeping PDF coordinate spaces out of Slint. Public Slint clipboard APIs were not sufficient for deterministic copy.
- **Decision:**
  - Extend the core contract with `DocumentEngine::page_text`, `PageText`, `PageTextChar`, `TextRange`, `TextHighlight`, and `HighlightColor`, plus `PustakaError::TextExtractionFailed`. `PdfBackend::page_text` follows the existing search coordinate normalization (`normalized_text_rect`) including intrinsic rotation; demo pages return empty text.
  - `PageText` provides selection text (normalized line endings), merged line-like selection rects, and caret-index hit-testing for drag selection.
  - Add a tiny `TextClipboard` platform trait with `SystemClipboard` backed by `arboard` (already present transitively via Slint's winit backend).
  - Desktop adds Select and Highlight toolbar tools. Select mode drags blue selection overlays with a floating Copy/Highlight/Clear + color swatch bar; `Ctrl/Cmd+C` copies and `Esc` clears. Highlight mode drags text directly into the active color, clicking an existing highlight removes it, and saved/search highlights rotate with each page.
- **Why:**
  - Character geometry extends the existing contract cleanly for mobile/web shells.
  - Deriving selection rects from character boxes handles multi-line selections without leaking PDF point coordinates.
  - A tiny clipboard trait keeps OS clipboard access testable and swappable.
- **Alternatives considered:**
  - **Shell-side PDFium text extraction** — rejected; duplicates core/backend logic.
  - **Slint-only clipboard calls** — rejected; no clean deterministic API for arbitrary plain text.
  - **Selection across multiple pages** — deferred; current drag selection works within one page, matching the immediate feature need.
- **Consequences:**
  - OCR/image-only pages return empty text until OCR populates a text layer (future tool).
  - Search and selection/highlight overlays now share the same rotation-aware normalized geometry pipeline.

## D-019 — Explicit individual page rotation picker

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** D-014 rotated both visible pages together from the toolbar/keyboard, which fixed common uniform spreads but made single-page correction ambiguous—especially when only one page in a spread is sideways.
- **Decision:**
  - Supersede the desktop targeting portion of D-014: the toolbar rotate button opens an explicit "Rotate a page" picker listing the visible page(s) separately (left and right in a spread) with rotate-left/right actions for each and current angles.
  - **View** menu exposes the same left/right page entries. `Ctrl/Cmd+[` / `Ctrl/Cmd+]` rotate the current/left page; `Ctrl/Cmd+Shift+[` / `Ctrl/Cmd+Shift+]` rotate the right page. Status messages name the specific rotated page.
  - Each action dispatches `ReaderAction::RotatePage { page_index, clockwise }` for exactly one page; neighboring pages and their rotations/cache/aspects stay unchanged. The picker disables/omits right-page controls when no right page is visible or on synthetic covers.
- **Why:**
  - Explicit targeting removes the risk of rotating a correctly oriented facing page.
  - Reuses the existing per-page session contract and rotation-aware cache/overlay pipeline.
- **Alternatives considered:**
  - **Keep spread-wide rotation with a modifier** — rejected; hidden modifier behavior is not explicit.
  - **Per-page overlay buttons on every page** — deferred; picker plus menu/shortcuts keeps the book face unobstructed and toolbar compact.
- **Consequences:**
  - Tests assert single-page rotation leaves neighbors untouched; the picker adds a modal-style popover to the stage chrome.

## D-020 — In-app page context menu and highlight recolor/clear controls

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Page actions were split across the toolbar and menus, so there was no direct target-aware action for a clicked page/highlight/comment. Highlight color could only be changed while a selection was active, existing highlights could not be recolored, and clearing highlights lacked explicit page/document commands.
- **Decision:**
  - Add an in-app overlay context menu opened by right-clicking an open page (including edge/corner zones, selection/comment surfaces, highlight positions, and comment pins). The shell maps the pointer into normalized page coordinates, resolves the clicked side/page and any highlight or comment at that point, and clamps the menu card inside the window.
  - Context actions are conditional: rotate the clicked page left/right, choose/recolor the highlight color (applies immediately when a highlight was clicked; otherwise sets the active color), remove the clicked highlight, clear highlights on the clicked page, clear all highlights in the document, and add/edit/delete the comment at that point.
  - Keep yellow/green/pink highlight color swatches visible in the toolbar (in addition to the selection action bar) so a color can be chosen before selecting text. Re-applying the same color/range updates the existing highlight in place instead of stacking duplicates.
  - Add "Clear All Highlights" to the Edit menu and context actions; page-clear removes only highlights on the clicked page.
- **Why:**
  - Coordinates page actions to the exact page/target the user clicked and reduces hunting through global chrome.
  - Color-before-select and in-place recolor match the mental model of a physical highlighter.
- **Alternatives considered:**
  - **Global-only highlight color dropdown** — rejected; still requires a selection or navigation away from the target.
  - **Default browser/native context menu interception** — rejected; Slint needs an in-app overlay for cross-platform page content.
- **Consequences:**
  - Right-click handlers must stay wired on new page-surface/TouchArea overlays; the base context surface sits under hit targets and interactive surfaces forward right-clicks.
  - Context menu geometry uses window logical pixels; off-screen clamping is best-effort within the app window.

## D-021 — Persistent anchored page comments

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Readers need to attach notes to specific page contents, keep them across restarts per document, and view/edit/delete them later without adding a full annotation-authoring backend.
- **Decision:**
  - Extend the core contract with `CommentId` (`u64`) and `PageComment { id, page_index, x, y, text }`. Anchors are display-normalized top-left coordinates in intrinsic page space (unrotated) and are rotated for display like selection/highlight geometry.
  - Add a `CommentStore` platform adapter (`comments.rs`) persisting `comments.txt` grouped by canonical document path, with escaped multiline/tab text, per-document caps, deduplication of replaced entries, and malformed-line tolerance.
  - Add a Comment toolbar tool (`TextTool::Comment`): clicking a page opens a multiline editor for a new comment there; numbered pins mark comments on visible pages and clicking a pin edits it. Add a comments drawer listing `Page N · position`, text preview, and Go/Edit/Delete actions, plus right-click context entries for add/edit/delete.
  - Comments are loaded on document open, saved on create/edit/delete/close, and cleared from shell state when closing a document.
- **Why:**
  - Small contract + platform store follows the existing highlights/positions pattern and stays portable to mobile/web.
  - Multiline comments with explicit edit/delete/jump satisfy the requested attach/view/manage workflow without pretending to write PDF annotations back into the file.
- **Alternatives considered:**
  - **Write PDF annotation objects** — deferred; requires authoring/write-back support and is out of scope for Phase 1.
  - **Single-line comments only** — rejected; notes commonly need line breaks.
- **Consequences:**
  - Comment anchors rotate with pages but do not reflow with text extraction changes (same limitation as highlights).
  - `comments.txt` stays local per device; no sync.

## D-022 — Persisted desktop window geometry

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Reading-position recall worked per document, but the desktop app itself reopened at the default window location/size instead of remembering where the user placed it on screen.
- **Decision:**
  - Extend `Preferences` (`preferences.txt`) with optional physical `WindowGeometry { x, y, width, height }` alongside `sound_enabled`. Incomplete, malformed, or too-small geometry is ignored on load.
  - On startup (before `run()`), restore the window size and position from saved physical pixels via Slint's `Window::set_size`/`set_position`. On quit-menu, normal window close/event-loop exit, and app exit, read `Window::size()`/`position()` and save.
  - Skip saving geometry while the window is fullscreen so fullscreen bounds do not overwrite the windowed placement.
- **Why:**
  - Uses Slint's cross-platform window API and existing preferences file without adding platform dependencies or document-keyed data.
  - Physical coordinates preserve position across mixed-DPI displays better than logical coordinates.
- **Alternatives considered:**
  - **Store geometry in reading positions or highlights** — rejected; window placement is an app preference, not per-document content.
  - **OS-specific window-state libraries** — deferred; unnecessary for basic location/size recall in Phase 1.
- **Consequences:**
  - If a monitor is disconnected, the saved position is applied as-is; display-visibility clamping is a future refinement.
  - Wayland compositors may ignore requested positions; macOS/Windows/X11 honor placement.

## D-023 — Expanded welcome PDF tool templates (Import/Export)

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** The welcome Tools launcher should visibly include basic common PDF tools such as split, merge, compress, export, and import as functional template/placeholder pages even though their deeper functionality comes later.
- **Decision:**
  - Extend `TOOL_CATALOG` with explicit **Import PDF** and **Export PDF** template entries (alongside Merge, Split, Compress, OCR/Scan, Organize Pages, Convert PDF, Extract Text, Print, Protect/Unlock, Sign & Fill, Redact, Add Watermark, Page Numbers).
  - Keep every non-reader entry `ready: false`, opening its existing template/placeholder page with planned capabilities and a placeholder notice; tools catalog tests assert the required tool names and that they remain placeholders.
- **Why:**
  - Makes the requested tool surface concrete and testable without scaffolding speculative engines or editing features.
- **Consequences:**
  - New tools should be added to `TOOL_CATALOG` first and promoted to `ready: true` only when implemented.

## D-024 — Welcome tool tiles, in-container placeholders, and native-style popup menus

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** The welcome Tools launcher was a full-width card list, tool placeholders covered the whole welcome page behind a Back button, the page context menu looked like a web card (gradient, heavy shadow, bordered pill buttons), highlight color required the always-visible swatches, and several icon-only controls lacked discoverable hover text.
- **Decision:**
  - Tools launcher becomes an auto-flowing grid of square tiles (icon over name, Ready/Soon status dot, hover tooltip with the tool description and name). Each catalog entry carries a stroke-path icon; tiles are 82px in a 290px pane, three across.
  - Selecting a Soon tile swaps the **recent-documents container** to the tool's template placeholder (category, title, description, planned capabilities, placeholder notice, Back/Open PDF actions) instead of a separate full page, so the tools rail stays visible and the selected tile is highlighted. A toggleable narrower tool pane remains a possible later refinement.
  - The page context menu is restyled as a native-style system menu: flat translucent dark card, small radius, thin border, plain 13px text rows with accent-blue hover, hairline separators, a quiet page-label caption, and no header/close chrome. A shared menu-row component (with optional color marker and check mark) is reused by the new **Highlight icon right-click color picker**, a small native-style menu anchored to the Highlight toolbar button (below it near the top of the window, above it near the bottom), dismissed by outside click, right-click, or Esc.
  - Hover tooltips (Slint `Tooltip`) are ensured on every icon-only control: toolbar icons, welcome tool tiles, highlight swatches (toolbar and selection bar), and comment pins (comment preview text).
- **Why:**
  - Tiles match common tool-launcher affordances and make room for more tools without a long text list.
  - In-container placeholders keep navigation context (tools rail + selected tile) and avoid page swaps.
  - Native-flat menus read as system UI on macOS/Windows/Linux dark themes and stay consistent across dock positions.
- **Alternatives considered:**
  - **Slint native `ContextMenuArea` menus** — deferred: the page menu needs the clicked highlight/comment resolved from the pointer position before items are enabled, which the native menu API does not pass through; restyling the overlay engine keeps that behavior identical.
  - **Keep full-page placeholders** — rejected; slower to scan between tools and documents.
- **Consequences:**
  - Tool tiles show names only; descriptions are available on hover and on the placeholder.
  - The highlight-color picker must close when the page context menu opens, on Escape, and on outside clicks (handled in Slint).

## D-025 — Tools menu, welcome drop box, popup highlight picker, and sound volume preference

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** The previous custom highlight-color overlay was not reliably visible from the toolbar icon, tool placeholders still carried a Back button although the tools rail is always on the same page, the welcome header duplicated the reader's Open PDF entry next to About, there was no drag-and-drop way to open a file, and page-flip sound had only an on/off toggle at full volume.
- **Decision:**
  - Replace the custom highlight-picker overlay with a real Slint `PopupWindow` anchored to the Highlight button (below it for top/left docks, above it for bottom/floating, shifted left for the right dock), opened by right-click on the icon or by a new corner chevron affordance that is left-clickable. Close-on-click policy dismisses it on outside click/Esc; rows reuse the native menu-row component and close the popup on selection.
  - Add a native **Tools** menu bar entry listing Flipbook Reader plus all placeholder tools. From the reader it first returns to the welcome page (closing the document, which saves its reading position); placeholder tools then show in the welcome container, and Flipbook Reader opens the file dialog from the welcome page.
  - Remove the placeholder Back button: re-clicking the selected tile (or its Tools-menu entry) toggles the container back to recent documents; Esc still closes the placeholder.
  - Welcome header: About becomes an icon-only button with a hover tooltip, and the header Open PDF button is removed (File/Open PDF, Ctrl/Cmd+O, the drop box, and the Flipbook tile remain).
  - Recent panel gains a drag-and-drop box (Slint `DropArea` as parent so drag events reach it under the click TouchArea): dropping a `.pdf` opens it (`DataTransfer::file_paths` checked in a pure callback), clicking opens the file selector, and `has-drag` highlights the box.
  - Persist page-turn sound volume (percent, default 70) in `preferences.txt` (`sound-volume`) via `Preferences`, apply it through `PageTurnSound::set_volume` on the audio thread, and expose a slider in the About dialog. The existing mute toggle is unchanged.
- **Why:**
  - A `PopupWindow` is positioned and dismissed by the windowing layer, so the picker cannot be mis-anchored or stuck under chrome; the chevron makes the dropdown discoverable without relying on right-click alone.
  - Menu + tiles + drop box give three consistent ways into the same open/tool flows.
- **Alternatives considered:**
  - **Keep the custom overlay and debug its anchoring** — rejected; the popup primitive removes the whole class of positioning problems.
  - **Separate volume-only settings window** — rejected for now; the About dialog already hosts app preferences-adjacent content.
- **Consequences:**
  - `IconButton` gains an optional chevron affordance and a children slot (for the popup).
  - Dropping non-PDF files onto the box is rejected by `can-drop` (no highlight, no action).

## D-026 — Settings page, workspace folder, print/edit actions, toolbar resequence, flip pipelining, and physical bookmarks

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** Settings were scattered (About-dialog volume slider only), the toolbar order grew organically with redundant always-visible highlight swatches beside the new dropdown, there was no folder workspace, no Edit-menu clipboard actions, no print entry point, rapid page navigation dropped input during flip animations, and bookmarks existed only as reading positions.
- **Decision:**
  - Add a tabbed **Settings** page (own menu-bar section, Ctrl/Cmd+,) grouping existing settings — toolbar position, compact tools pane, sound on/off + volume, fast flips — plus an Experimental tab holding a disabled MCP-bridge placeholder. New persisted preferences (`tools-pane-compact`, `flip-fast`, `workspace-dir`) live in `preferences.txt` alongside sound/window geometry. The About dialog keeps credits/shortcuts only.
  - Welcome Tools pane toggles between the full tile grid and a compact icon-only strip (68px, single column) via the pane header button, View menu checkable item, or Settings; the choice persists.
  - **File > Open Folder** (native folder picker) fills a Workspace section between the drop box and recents with the folder's PDFs (sorted, capped); the folder persists and is restored on launch; rows open the file, and the section can be cleared.
  - Edit menu gains Cut (copy selection + clear it; PDF content stays read-only), Copy, Paste PDF Path (opens the clipboard path if it is an existing `.pdf`), and Copy Page Text, with Ctrl/Cmd+X/C/V/P/B/, shortcuts in the reader.
  - Print (toolbar icon, File > Print, Ctrl/Cmd+P) sends the open document's file to the system spooler (`lp` on macOS/Linux, PowerShell print verb on Windows) and reports the result in the status bar; the built-in demo prints from a temp copy of its bytes.
  - Toolbar is resequenced to: open, home, page nav, select, highlight, search, rotate, bookmark, zoom/fit (new fit icon), print, fullscreen, comment, sound, comments pane, dock, about. Always-visible highlight swatches are removed (dropdown + selection bar + context menu remain); the highlight chevron trigger is enlarged to a full-height strip on the button's right edge.
  - Page flips pipeline: navigation during a flip queues clamped steps drained one per completed flip in `tick`, and prev/next hit zones stay enabled during animations. An optional fast-flip preference halves flip duration.
  - Physical bookmarks: a toolbar button / Ctrl/Cmd+B / context-menu toggle marks the current or clicked page; a rotated notched ribbon is rendered on that page and bookmarks persist per document in `bookmarks.txt` (`BookmarkStore`, sorted page indices).
  - Welcome tagline is shortened to "Native PDF flipbook reader".
- **Why:**
  - A dedicated settings page gives future settings (e.g. MCP) a stable home instead of scattering dialogs.
  - Queued flips remove the dead time/lost input when holding arrow keys or clicking edges rapidly.
- **Alternatives considered:**
  - **In-app print dialog rendering pages** — deferred; platform spooler printing of the original file preserves quality/settings handled by the OS print system. (A native in-app print panel remains future work.)
  - **Cut that edits PDF content** — rejected; the reader is read-only, so Cut copies + clears the selection only.
- **Consequences:**
  - Printing sends the whole document; page-range printing is future work.
  - Queued flip steps clamp to ±8, so very long key holds still settle at boundaries.

## D-027 — Hover-armed Select exception for selection popup and cross-OS print preview dialog

- **Status:** accepted
- **Date:** 2026-12-23
- **Context:** Hovering the page block arms the Select tool and leaving disarms it, but moving from selected text to the floating Copy/Highlight bar crosses off the page and previously cleared the selection before the bar could be clicked. Print also relied on a platform-specific macOS PDFKit/objc2 panel, which added external crates solely for printing and did not provide previews on other platforms.
- **Decision:**
  - Leaving the page disarms the hover-armed Select tool only when there is no active selection. An active selection keeps the tool armed so the pointer can reach the floating selection bar; clearing or highlighting the selection while the pointer is off the page disarms the tool after the action.
  - Print opens an in-app Slint dialog showing the current page rendered through the existing engine cache, prev/next preview stepping, and All pages / Current page / Custom range options. Confirming sends the document (or CUPS `page-ranges` range on macOS/Linux) through the existing OS spooler adapter; Windows accepts All pages only for now. No external print-only crates are added.
  - Re-apply the non-print parts of the reverted commit: OS file-drop indication through winit events, tab-like tools with the reader as default, page navigation after fullscreen and the comment tool after bookmark, compact pane toggle sizing, and shared Workspace/Recent vertical space.
- **Why:**
  - The selection bar lives outside the page hit area, so disarming on leave made Copy/Highlight unreachable exactly when it was shown.
  - A Slint preview dialog is identical across desktop OSes, reuses existing rendering, and keeps the platform layer to a small spooler adapter.
- **Alternatives considered:**
  - **Native NSPrintPanel via PDFKit + objc2 crates** — rejected; added external dependencies solely for printing and was macOS-only.
  - **Require selection popup to be inside the page hit box** — rejected; pointer travel still crosses outside the page bounds.
- **Consequences:**
  - The hover-armed tool can stay armed while a selection is active and the pointer is elsewhere; it disarms on Clear/Highlight/Esc or when leaving the page without a selection.
  - Printing on Windows does not yet support page ranges; macOS/Linux use CUPS `lp -o page-ranges=...`.

## D-028 — UI polish: tooltips, dashed drop target, flip-zone priority, marker highlights

- **Status:** accepted
- **Date:** 2026-12-23
- **Context:** Several small desktop UI issues remained: Slint tooltip hover trackers were declared before their TouchAreas and got skipped by hover routing, the welcome drop box only changed colors while receiving a drag, the compact tools-pane toggle still did not match the 40×40 tool tiles, the text-selection surface covered the corner/edge flip triggers when Select was armed, and outlined highlight rectangles read like HTML boxes instead of natural highlighting.
- **Decision:**
  - Declare every `Tooltip` after its sibling interactive `TouchArea` (and any chevron/child content) so the synthesized hover-tracking `TooltipArea` is visited first and observed instead of being skipped.
  - Draw the welcome drop box border with a reusable rounded `DashedBorder` (four corner arcs plus short edge dashes); keep the dashed outline in both states and brighten/thicken it while a drag hovers.
  - Size the compact tools-pane toggle to 40×40 with a 20px glyph and 10px radius, matching compact `ToolTile`.
  - Declare the text-selection drag surface before the corner and side-edge hit-target zones so flip triggers stay on top for hover preview and clicks while Select or Highlight is armed.
  - Remove borders from saved highlights, the active selection, and search highlights, using semi-transparent marker-style fills instead.
- **Consequences:**
  - Toolbar, tile, swatch, comment-pin, and pane-toggle tooltips are visible on hover after the standard delay.
  - Text highlighting looks like ink on the page; selection remains distinct through its blue fill.
  - The outer corners and side edges of a page always belong to page-turn triggers, even with text tools active; interior text selection is unaffected.

## D-029 — Optional PDF first/last pages as physical covers

- **Status:** accepted
- **Date:** 2026-12-23
- **Context:** The default synthetic hardcovers are built from metadata, but some PDFs already include designed front and back covers as their first and last pages. Readers need a way to show that PDF cover content on the existing hardcover shell without losing the leather rim, spine, tooling, sheen, or book pagination behavior.
- **Decision:**
  - Extend the core contract with `ReaderAction::SetPdfCoverPages(bool)` and `ReaderState { cover_pages_from_pdf, front_cover_page, back_cover_page }`.
  - `ReaderSession` keeps synthetic covers by default. When enabled (requires at least two pages), the first and last PDF pages render as the physical front/back covers and are excluded from interior spreads/single navigation; `GoToPage`, spread alignment, and position normalization map first/last pages to the cover states and clamp short documents safely. Toggling the mode normalizes the current position.
  - Persist `cover-pages-from-pdf` in `preferences.txt` (default off). Expose the toggle as View > Use PDF First & Last Pages as Covers, in Settings > Covers and presentation, and `toggle_pdf_covers` in the shell.
  - Render the cover page images with the PDF page rotation/aspect and display them inside the existing hardcover chrome: `ClosedHardcover` prints the page in its art area (leaving the leather rim and tooling intact), and `CoverPlate` paints the page under the tooling/spine falloff so cover-opening/closing transitions preserve the current look.
  - Also fix the compact tools pane alignment: use a 70px pane (40px exact content column after 14px padding and 1px border), a 40px start-aligned compact header without the full-pane spacer, and a 40×40 / 20px-glyph toggle matching the icon tiles.
- **Why:**
  - Cover-page pagination belongs in portable session state so mobile/web shells can reuse the same semantics.
  - Rendering the PDF pages inside the existing board chrome preserves the hardcover identity while showing real cover content.
- **Alternatives considered:**
  - **Replace the hardcover with the raw PDF page** — rejected; loses the realistic leather/spine/tooling framing.
  - **Always treat first/last pages as covers** — rejected; hides real content for PDFs without designed covers, so the default stays off.
- **Consequences:**
  - Document keys/preferences continue to be independent of cover mode; toggling may adjust the current reading position.
  - One-page PDFs ignore PDF cover mode and keep synthetic covers.
  - Refined by D-033: in PDF-cover mode the generated hardcover parts blend with the cover page's sampled edge tone and the page is drawn at its natural page rectangle rather than stretched across the board.

## D-030 — Shell-side drawing/text annotations, page image copy/export, and presentation mode

- **Status:** accepted
- **Date:** 2026-12-23
- **Context:** Readers asked to draw and add text directly over the PDF page layer, copy or export the page as an image, and present the book fullscreen with annotations and presentation controls. The PDF file itself remains read-only.
- **Decision:**
  - Extend the contract with `NormalizedPoint` (+ `rotated_clockwise`), `InkColor`, `PageStroke`, `TextAnnotationId`, and `PageTextAnnotation` (intrinsic display-normalized coordinates, width/height fractions).
  - Add platform persistence stores `StrokeStore` (`strokes.txt`) and `TextNoteStore` (`text-annotations.txt`) keyed by canonical document path, matching the existing highlights/comments pattern with escaped text, caps, and malformed-line tolerance.
  - Add desktop Draw and Text tools (`TextTool::Draw`/`Text`), slide-out ink bar (Ink/Red/Blue/Green, Thin/Medium/Thick), drag-to-draw surfaces, text placement/editor dialog with edit/delete, rotation-aware `Path`/text overlays above the PDF, and Edit/context cleanup actions (`Clear Drawings & Text on This Page`, `Clear All Drawings & Text`).
  - Add page image copy/export: `ImageClipboard::set_image_rgba` via `arboard` image-data, `FileDialog::save_png` via `rfd`, and a dependency-free RGBA8 PNG encoder (`image_export.rs`, stored DEFLATE blocks). Current/context page renders use existing page rotations; shell annotations are not flattened.
  - Add presentation mode (F5/View/Settings): fullscreen, hidden toolbar/search/comments/status/welcome chrome, a clean stage with a bottom bar (prev/next, page label, show/hide annotations, Draw/Text toggles, Exit), Esc exit restoring prior fullscreen state, and `annotations-visible` gating of saved highlights/comments/drawings/text so slides can be shown clean.
- **Why:**
  - Coordinates and color types live in the portable contract so future shells can reuse annotation semantics.
  - Storing overlays separately keeps PDF rendering/read-only guarantees and avoids adding heavy annotation/PDF-writing dependencies.
  - A stored-DEFLATE PNG encoder avoids extra image-codec crates while writing standards-compliant lossless PNGs.
- **Alternatives considered:**
  - **Write annotations into the PDF** — deferred; would require authoring/write-back support and larger dependencies.
  - **Add an image codec crate** — rejected; lossless stored-DEFLATE PNG is sufficient and dependency-free.
  - **Include annotations in page exports** — deferred; export currently captures the rendered PDF page bitmap at page rotation.
- **Consequences:**
  - Annotation data is device-local per document; clearing a page/document removes overlay data but never edits the PDF.
  - Presentation mode toggles fullscreen and restores the prior fullscreen state on exit or document close.
  - `arboard` now enables its `image-data` feature (and transitive image dependencies) in the desktop platform crate.

## D-031 — Copy selected text from the page context menu

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** Right-clicking a page while text was selected opened the in-app context menu, but the menu had no Copy action for the active selection, forcing readers back to the floating selection bar or Ctrl/Cmd+C.
- **Decision:**
  - When `selection-active` is true, render a "Copy selected text" `ContextMenuRow` at the top of the page context menu (after the page-label caption and before page rotation), followed by a separator.
  - Add a `context-copy-selection` Slint callback wired to the existing `copy_selection` logic; activating it closes the context menu, copies the selection through the platform clipboard, and preserves the selection so it remains visible and repeatable.
- **Why:**
  - Copy is the most common action on selected text and belongs at the top of a native-style context menu.
  - Reusing the existing selection copy path keeps clipboard behavior and status messages identical to the floating bar and Edit menu.
- **Alternatives considered:**
  - **Always show a disabled Copy row** — rejected; the menu is already long and selection-specific actions should appear only when applicable.
  - **Clear the selection after copying** — rejected; existing Copy behavior leaves the selection visible for further actions.
- **Consequences:**
  - The context menu height adjusts automatically when a selection is present; no persistent data or core contract changes are needed.

## D-032 — Content-aware flip trigger zones

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** The corner and side-edge page-turn triggers were large fixed rectangles layered above the text-selection surface. On pages with small margins or content near the edges, readers could hover and preview the fold but could not start a text selection there because the trigger intercepted the click.
- **Decision:**
  - Compute the display-normalized bounding box of every visible page's extracted text (rotated with the page's shell rotation) in `push_text_overlays`, and derive empty left/right/top/bottom margins around it.
  - Expose six normalized margin properties (`prev-edge/top/bottom-margin`, `next-edge/top/bottom-margin`) to Slint. Clamp the corner and edge `TouchArea` widths/heights to those margins (plus the existing hardcover overhang), so triggers occupy only the empty frame outside text/content.
  - In single-page view both prev and next triggers use that page's margins; pages with no text boxes keep the full trigger reach (default margin 1.0), and closed covers are unchanged.
- **Why:**
  - Content-aware geometry resolves the conflict between keeping flip triggers on top for hover previews and allowing text selection at page edges without adding pointer-routing callbacks or moving selection surfaces above the triggers.
  - Reusing the existing `PageText` geometry keeps the shell aligned with the portable text-selection contract and avoids new PDF queries.
- **Alternatives considered:**
  - **Move the selection surface above the triggers whenever Select/Highlight is armed** — rejected; restores the earlier problem where the flip affordance could not be hovered/clicked near corners.
  - **Shrink triggers to fixed small pixel strips** — rejected; still overlaps text on PDFs with narrow margins and wastes trigger area on pages with wide margins.
- **Consequences:**
  - Flip/peel hover previews appear only while the pointer is in the empty margin around page text; text-heavy pages may have small turn-trigger zones at the page edge (the hardcover overhang still responds).
  - Refines D-028's statement that outer corners/edges always belong to page-turn triggers; they now do so only outside text/content bounds.
  - No persistent state or core contract changes; rotating a page recomputes the margins for the rotated text bounds.

## D-033 — Blend PDF cover pages across generated hardcover parts

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** With PDF first/last pages used as covers, the closed board still showed default hardcover leftovers (brown/gold spine strip, raised bands, board-edge thickness, warm sheen, border) and the outer casing/transition chrome kept the leather palette. Stretching the cover image across the enlarged board also zoomed/distorted the page content.
- **Decision:**
  - Sample the median color of the rendered cover image's border pixels in Rust and expose `front-cover-tint` / `back-cover-tint` to Slint (fallback `#f7f4ee`).
  - In `ClosedHardcover` PDF-cover mode, paint the PDF cover image at the exact page rectangle (`art-x/art-y/art-width/art-height`) so the page is not zoomed or stretched, fill the generated overhang/spine/rim with the sampled tint, and render the spine strip, raised bands, board thickness, and sheen as neutral/tinted shading rather than brown/gold leather.
  - Blend the open-book casing, cover-transition endpaper backdrop, `CoverPlate` background, turning board thickness, and edge-on board cross-section with the sampled cover tint(s) while keeping all generated hardcover structure (overhang, spines, hinges, board thickness, tooling shapes).
- **Why:**
  - Cover artwork stays at its natural aspect while the hardcover remains a realistic generated object that visually continues the PDF page's edge color (usually white).
  - Sampling the border instead of hardcoding white also blends colored/dark PDF covers.
- **Alternatives considered:**
  - **Stretch/zoom the PDF page across the full hardcover board** — rejected; distorts the cover and obscures the natural page frame.
  - **Remove the generated hardcover rim/spine/edge parts in PDF-cover mode** — rejected; loses the hardcover book identity.
  - **Hardcode a white extension color** — rejected; leaves visible seams on non-white covers.
- **Consequences:**
  - Non-uniform cover edges use one median tone for the extended parts, so covers with multicolored borders may show a subtle transition at the page edge.
  - Toggling PDF cover mode recomputes tints during refresh; no persistent state or core contract changes.

## D-034 — Highlight tool in the presentation floating toolbar

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** Presentation mode's bottom bar exposed Draw and Text annotation tools but not Highlight, so readers could not highlight text while presenting without leaving presentation mode.
- **Decision:**
  - Add a `Highlight` `ToolButton` to the presentation floating toolbar between Draw and Text, toggling `tool-mode` 2 via the existing `set-tool` path and showing the active state; widen the bar cap from 792px to 860px to fit it.
- **Why:**
  - Reuses the existing Highlight tool drag/apply/remove behavior and current highlight color, keeping presentation and normal reading tools consistent.
- **Alternatives considered:**
  - **Add highlight-color swatches to the presentation bar** — deferred; the current color persists from the main toolbar and keeps the presentation bar compact.
- **Consequences:**
  - Highlighting works in presentation mode using the currently selected highlight color; no new Rust callbacks or persistent state are required.

## D-035 — Open-hardcover casing depth and rolled-in corners

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** In the open hardcover view (pages inside with only the cover edges visible around them), the page block looked pasted onto the cover casing: there was no gutter shadow, lip, or corner turn-in separating pages from the cover, and the hardcover corners read flat.
- **Decision:**
  - Add a `HardcoverCasingDepth` overlay anchored to the existing page rectangle within the `52px × 36px` hardcover overhang.
  - Paint a recessed gutter shadow along the top, bottom, left, and right edges of the page block.
  - Paint rolled/turned-in cover lips along the top, bottom, and fore-edges (left/right), leaving the spine side untouched.
  - Add 45-degree turned-in corner folds where the three rolled edges meet, plus small rolled corner tips tucked over the page corners for extra depth.
- **Why:**
  - Neutral shadow/highlight tones blend with both default hardcover colors and PDF-sampled cover tints.
  - Working in the existing overhang geometry preserves cover sizing, page aspect, flip triggers, and transitions without changing core rendering.
- **Alternatives considered:**
  - **Shrink/inset the page rectangles** — rejected; would change book aspect, page size, and trigger geometry across spread/single modes.
  - **Modify only the outer casing gradient** — rejected; could not express rolled lips, 45-degree corner folds, or edge gutter shadows.
- **Consequences:**
  - The open-hardcover overlay is purely visual (no pointer interception); corner roll tips slightly overlap page corners by design.
  - Closed hardcover and cover-transition states are unchanged except where the casing shell is already shown.
  - Refined by D-036: the inward/over-page depth cues read reversed; depth was moved onto the cover rim.

## D-036 — Put open-hardcover depth on the cover rim, not on pages

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** D-035 placed shadows, rolled lips, and corner tips over the page block, which made the depth read backwards (as if covers sat above the pages). The desired modern look needs pages to feel like the clean top layer, with the cover casing recessed beneath them and depth visible on the exposed cover rim.
- **Decision:**
  - Remove all shading and corner shapes that overlap the page rectangle; `HardcoverCasingDepth` now paints only on the `26px` side / `18px` top-bottom cover rim.
  - Reverse the shadow direction: soft shadows originate at the page boundary and fade outward onto the cover tray, with slightly stronger falloff on bottom/right.
  - Keep pages pristine and add a crisp outer tray edge (subtle top/left highlight, bottom/right dark hairline) plus a fine bevel just inside the cover's outer edge.
  - Replace the rolled in-page corner tips with full 45-degree mitered corner panels on the cover rim, carrying the folded-corner depth without covering page artwork.
- **Why:**
  - Reads as a raised page block sitting on a recessed, thick cover board rather than covers tucked over page corners.
  - Neutral translucent shadows/highlights blend with both default hardcover colors and PDF-sampled cover tints.
- **Alternatives considered:**
  - **Keep inward shadows but lighten them** — rejected; the direction still implies covers sit above pages.
  - **Add a solid drop shadow around the whole book** — rejected; it would not communicate the page-to-cover separation inside the casing.
- **Consequences:**
  - Pages stay unobstructed, especially at the corners where page-turn affordances and text selection live.
  - Depth is subtle on very dark default covers because outer shadows darken dark leather; the outer bevel and corner miter highlights keep the rim readable.

## D-037 — TOC/pages drawer and PDF hyperlink contract

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** PDF outlines were only used for status text and had no UI, and link annotations were not exposed by the core contract, so readers could not jump through a table of contents, browse a page list, or follow internal/external links in PDFs.
- **Decision:**
  - Extend the portable contract with `OutlineItem.url`, `PageLink { rect, target }`, and `LinkTarget::Page | Uri`; add `DocumentEngine::page_links(handle, page_index)` (and the matching `PdfBackend` method) returning display-normalized rectangles with intrinsic page rotation applied, reusing the text-rect normalization.
  - In PDFium, map link annotations from `destination()` / `LocalDestination` and `Uri` actions; ignore launch, remote/embedded destination, and unsupported actions so untrusted PDFs cannot trigger local execution. Map external bookmark actions to `OutlineItem.url`.
  - Desktop opens external links through a new platform adapter (`pustaka_platform_desktop::urls`) using the OS default handler (`open` / `xdg-open` / `rundll32`); only normalized `http`, `https`, and `mailto` URIs (plus bare hosts promoted to `https://`) are accepted, and `file:`, `javascript:`, path-like, control/whitespace, and malformed schemes are rejected. Internal `Page` links and TOC entries dispatch `ReaderAction::GoToPage`.
  - Add a toolbar Contents button that toggles a right-side sliding Contents & pages drawer (`animate x`) with Contents and Pages tabs. When opening, Contents is selected if the flattened outline has entries, otherwise Pages. Nested outline rows are indented with page labels or external-link markers; Pages lists every page and highlights the visible page(s).
  - Load and flatten the outline when a document opens, cache per-page link annotations lazily, and render hover-highlighted, tooltip-bearing link hit areas over the visible pages. Read mode activates links directly; when the Select tool is armed (including its hover auto-arm), holding Cmd/Ctrl temporarily suspends selection on pages that contain links so the link layer wins with a hand cursor and link clicks, and releasing the modifier restores text selection. Annotation tools keep their surfaces; flip-trigger zones remain above links and right-click still opens the page context menu.
- **Why:**
  - Keeping link extraction and normalization in the core makes mobile/web shells reuse identical geometry and targets, while URL opening stays a platform adapter responsibility.
  - Gating link interaction behind Cmd/Ctrl while Select is armed avoids stealing drags/clicks from text selection, while still giving links a familiar modifier-click path; highlighting, comment, draw, and text tools remain untouched and the existing flip-trigger/context-menu routing stays intact.
- **Alternatives considered:**
  - **Open links from PDFium actions directly in the core** — rejected; core must remain platform-agnostic and must not execute OS launch actions.
  - **Render link boxes permanently on the page** — rejected; permanent outlines clutter the book look, so subtle hover feedback plus pointer cursor and tooltip are used.
  - **Open drawer only when a TOC exists** — rejected; the Pages tab is still useful without an outline, and the drawer explains the missing TOC while defaulting to Pages.
- **Consequences:**
  - PDFs remain read-only (link annotations are only read and overlaid; TOC navigation is state-only).
  - New fixture `shared/fixtures/links.pdf` covers internal/external link extraction, a rotated page link rectangle, nested outline entries, and an external bookmark; demo backend returns no links while still validating page range.
  - Safe URI filtering blocks potentially malicious `Launch`/`file:`/script links; web and mail links open externally in the OS handler.

## D-038 — Search box clipboard paste and right-click paste menu

- **Status:** accepted
- **Date:** 2026-12-24
- **Context:** Pasting into the document search field did not work: the native menu bar's global Ctrl/Cmd+V **Paste PDF Path** shortcut is consumed before Slint's text input receives the key event, and the search field had no right-click paste menu.
- **Decision:**
  - Track whether the search text input has focus on the Slint root (`search-input-focused`) and make the Edit menu's `Ctrl/Cmd+V` item contextual: titled **Paste** and applying to the search query when the search field is focused, otherwise keeping **Paste PDF Path** and leaving keyboard focus in the query when it is active.
  - Since the native menu bar can intercept the shortcut before widget delivery, Rust asks the search field to paste at its current caret/selection through a monotonically increasing `search-paste-tick` property; the field also handles Ctrl/Cmd+V (and Ctrl/Cmd+A) directly in its key handler when events reach it.
  - Add a compact right-click PopupWindow menu on the search field (transparent TouchArea behind the TextInput catches ignored right-clicks) with **Paste** and **Select all** actions using `TextInput.paste()` / `select-all()`, preserving caret/selection and returning focus to the input.
- **Why:**
  - Restores the standard desktop expectation that Ctrl/Cmd+V and right-click Paste work in any focused text box, without removing the existing **Paste PDF Path** feature outside the search box.
- **Consequences:**
  - Clipboard reads continue through the existing Slint/winit clipboard integration; PDFs remain read-only and no new dependencies are added.
  - Search field context actions are UI-only; the core search contract is unchanged.
