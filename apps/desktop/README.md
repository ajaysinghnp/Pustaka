# Pustaka Desktop (Phase 1)

Slint-based native desktop shell for Windows, macOS, and Linux.

## Run

```bash
./scripts/fetch-pdfium.sh   # once per machine: downloads libpdfium to shared/vendor
cargo run -p pustaka-desktop
```

Requires Rust 1.85+ (tested with 1.92). Slint is pinned to `=1.18.1` because
newer Slint releases require Rust 1.95+.

On Linux, audio playback compiles against ALSA (`libasound2-dev` on Debian/Ubuntu
or `alsa-lib-devel` on Fedora).

The development profile optimizes dependencies and the workspace (`opt-level`
in the root `Cargo.toml`) so page turns stay smooth with `cargo run`. Slint
uses the GPU-accelerated femtovg renderer by default and keeps the software
renderer as a fallback (`SLINT_BACKEND=winit-software`).

## PDFium library resolution

`pdfium-render` binds dynamically at runtime. `PdfiumBackend` looks for
`libpdfium` in this order:

1. `PDFIUM_LIB_PATH` (full path to the shared library).
2. Next to the executable: `libpdfium.dylib` / `libpdfium.so` / `pdfium.dll`,
   plus `lib/`, `bin/`, `pdfium/`, and macOS `Contents/Frameworks/`.
3. Development vendor folder: `shared/vendor/pdfium/<platform>/lib/`
   (created by `scripts/fetch-pdfium.sh`).

Current bundle release: PDFium `chromium/8179`, matching the `pdfium_8179`
feature in `pdfium-render = "=0.9.7"`.

## What works now

- **Welcome/home page** on launch: a scrollable tools launcher (Flipbook Reader
  marked "Ready"; Merge, Split, Compress, OCR/Scan, Organize Pages, Convert
  PDF, Extract Text, Print, Protect/Unlock, Sign & Fill, Redact, Add Watermark,
  and Page Numbers marked "Soon") plus a recent-documents list. Each Soon tool
  opens a template/placeholder page listing its planned capabilities (no
  functionality yet). The built-in 12-page **demo document** from
  `shared/fixtures/demo.pdf` is always the first recent item; up to four saved
  recent files follow. Clicking any entry opens it.
- **Open PDF** via native dialog; real local PDFs load through PDFium and are
  saved to recent files. **File > Home** closes the document and returns to the
  welcome page.
- **Resume reading position**: the last stable location (front cover, spread,
  page, or back cover) is saved per document and restored when the same PDF is
  reopened, including across app restarts. Positions are stored by canonical
  path in the app data directory.
- **Text selection, copy, and highlighting**: arm the Select tool in the toolbar
  and drag across page text for a blue selection; the floating selection bar
  offers **Copy**, **Highlight**, **Clear**, and yellow/green/pink swatches
  (`Ctrl/Cmd+C` copies too, `Esc` clears). The Highlight tool drags text into a
  color highlight directly; clicking an existing highlight removes it. Saved
  highlights persist per document, follow per-page rotation, and reuse PDFium
  character geometry extracted through the core contract.
- Metadata title/author and page count; encrypted PDFs report a password error.
- Single-page / two-page spread auto layout (breakpoint 906 logical px).
- Hardcover book shell with synthetic front and back covers built from
  document metadata (title, author, page count). Covers contain no PDF page:
  spread mode runs `FrontCover -> 1-2 -> 3-4 -> ... -> BackCover` and single
  mode runs `FrontCover -> 1 -> 2 -> ... -> N -> BackCover`, so the first and
  last PDF pages are always real interior content. The back cover mirrors its
  spine to the right.
- Center binding gutter, directional face shading, paper edges, and a slim
  hardcover frame around the resting page block.
- Page-turn animation with cast shadows and an edge-on paper ribbon for paper
  pages; hardcover front/back covers turn as rigid planes rotating around the
  spine hinge (full cover artwork foreshortens with the plane, with perspective
  scale, shading, visible board thickness, and an edge-on board cross-section)
  instead of paper curl/fold or width-clipped artwork.
- Hover triggers in two-page mode: open-spread corners show dog-ear folds and
  outer edges peel back to preview a sliver of the adjacent page (a cover-colored
  sliver at the first/last spread). Closed hardcovers render as two separate
  layers: the pages stay in an inside page block while a rigid cover shell
  (leather board, spine, tooling, metadata cover plate, board-edge thickness)
  sits on top; any corner/side hover swings the whole rigid board plane around
  its spine hinge (artwork foreshortens with the plane) and reveals the actual
  first or last interior page beneath.
- Native menu bar: **File** (Open PDF, Home, Quit), **Edit** (Find in Document,
  Find Next/Previous, Close Search), **View** (zoom, fullscreen, page-turn
  sound, search), **Go** (first/previous/next/last page), and **Help**
  (Keyboard Shortcuts, About Pustaka).
- Navigation: next, previous, go-to-page input, Home/End, Left/Right arrows,
  PageUp/PageDown, Space (next page when fit; hold-Space pans when zoomed),
  Up/Down arrows zoom in/out, `+`/`-`/`0` zoom/reset, `F`/`F11` fullscreen,
  `M` sound toggle, `Esc` closes About/search/dock menu or exits fullscreen.
- Document-wide text search (`Ctrl/Cmd+F`, toolbar **Find**, or **Edit >
  Find in Document**): search drawer with live query, match-case and whole-word
  toggles, match count summary, previous/next (`F3` / `Shift+F3`), clickable
  page snippets with direct page jumps, and normalized yellow highlight
  overlays on visible pages (active match stronger; hidden during flips and
  synthetic covers). `Esc` closes search.
- Modern grouped icon toolbar (primary actions, page navigation, zoom, text
  tools, and view/window pills including the rotate picker) with hover
  tooltips showing each action and its shortcut. Compact mode fits narrower
  windows; dockable at top, left, right, bottom, or floating (via the Dock
  picker), with the left vertical dock as the default to maximize book scale.
- Explicit per-page rotation: the rotate toolbar button opens a picker that
  lists the visible page(s) separately (left page and right page in a spread)
  with rotate-left/right buttons for each, so one page can be rotated without
  affecting its neighbor. `Ctrl/Cmd+[` / `Ctrl/Cmd+]` rotate the current/left
  page counter-clockwise/clockwise and `Ctrl/Cmd+Shift+[` / `Ctrl/Cmd+Shift+]`
  rotate the right page. Rotation is remembered per page, rendered through
  PDFium, cached by page+rotation, and search/saved-highlight/selection overlays
  follow the page. Left/right pages may keep independent aspect ratios.
- Hold-Space hand panning while zoomed: pressing and holding Space switches the
  stage cursor to a grab hand; drag to pan the enlarged book within clamped
  bounds (grabbing cursor while dragging). Release Space to return to normal
  input; at fit scale Space still turns to the next page.
- The unmatched half of an odd final spread renders as blank paper white,
  matching PDF pages instead of exposing the dark stage background.
- About / shortcuts dialog accessible from the toolbar, welcome page, and
  **Help > About Pustaka**, showing version, license, repository, credits, and
  keyboard shortcuts.
- Zoom in/out/reset (50%–300%), fullscreen, resizable window with maximize.
- Page-turn sound: five embedded paper-foley WAVs play on a dedicated audio
  thread when a flip starts, chosen at random without immediate repeats.
  Toggle it with the **Sound/Muted** toolbar button or `M`; the preference is
  saved in the app data directory. Missing audio devices are handled silently.
- Per-page bitmap cache keyed by page and rotation (LRU, bounded by page count
  and byte budget) so page turns, resizes, and rotation toggles reuse renders
  where possible.

## Layout

- `ui/main.slint` — window, welcome page, grouped toolbar, search drawer,
  About dialog, book stage, status bar.
- `src/app.rs` — welcome/tools/recents models, engine/session wiring, reading-
  position restore/save, search drawer, selection/copy/highlight state,
  explicit per-page rotation, page cache, rendering to Slint images.
- `src/main.rs` — bootstrap + shared 16 ms timer.

## Next steps

1. Add background prefetch for adjacent pages and loading indicators.
2. Add TOC panel (backend already exposes outlines) and thumbnail strip.
3. Refine the page turn with a curl/3D mesh and add drag-to-turn.
4. Implement the placeholder PDF tools (starting with Merge/Split/Compress/OCR)
   and their template pages.
5. Improve fit-width/fit-page zoom modes.
6. Bundle libpdfium and package installers for Windows/macOS/Linux.
