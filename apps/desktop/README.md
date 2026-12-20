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

- **Welcome/home page** on launch: a tools launcher (Flipbook Reader enabled;
  Merge/Split/Compress placeholders marked "Soon") plus a recent-documents list.
  The built-in 12-page **demo document** from `shared/fixtures/demo.pdf` is
  always the first recent item; up to four saved recent files follow. Clicking
  any entry opens it.
- **Open PDF** via native dialog; real local PDFs load through PDFium and are
  saved to recent files. **File > Home** closes the document and returns to the
  welcome page.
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
- Native menu bar: **File** (Open PDF, Home, Quit), **View** (zoom, fullscreen,
  page-turn sound), and **Go** (first/previous/next/last page).
- Navigation: next, previous, go-to-page input, Home/End, arrow keys,
  PageUp/PageDown, Space, `F`/`F11` fullscreen, `M` sound toggle, `Esc` exits
  fullscreen or closes the dock picker.
- Dockable toolbar: top, left, right, bottom, or floating (via the Dock picker).
- Zoom in/out/reset (50%–300%), fullscreen, resizable window with maximize.
- Page-turn sound: five embedded paper-foley WAVs play on a dedicated audio
  thread when a flip starts, chosen at random without immediate repeats.
  Toggle it with the **Sound/Muted** toolbar button or `M`; the preference is
  saved in the app data directory. Missing audio devices are handled silently.
- Per-page bitmap cache (LRU, bounded by page count and byte budget) so page
  turns and resizes do not re-render pages or re-copy buffers.

## Layout

- `ui/main.slint` — window, welcome page, toolbar, book stage, status bar.
- `src/app.rs` — welcome/recents model, engine/session wiring, page cache,
  rendering to Slint images.
- `src/main.rs` — bootstrap + shared 16 ms timer.

## Next steps

1. Add background prefetch for adjacent pages and loading indicators.
2. Add TOC panel (backend already exposes outlines) and thumbnail strip.
3. Refine the page turn with a curl/3D mesh and add drag-to-turn.
4. Improve toolbar/tooltips and fit-width/fit-page zoom modes.
5. Bundle libpdfium and package installers for Windows/macOS/Linux.
