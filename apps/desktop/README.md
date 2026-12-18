# Pustaka Desktop (Phase 1)

Slint-based native desktop shell for Windows, macOS, and Linux.

## Run

```bash
./scripts/fetch-pdfium.sh   # once per machine: downloads libpdfium to shared/vendor
cargo run -p pustaka-desktop
```

Requires Rust 1.85+ (tested with 1.92). Slint is pinned to `=1.18.1` because
newer Slint releases require Rust 1.95+.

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

- Built-in 12-page **demo document** from `shared/fixtures/demo.pdf`.
- **Open PDF** via native dialog; real local PDFs load through PDFium.
- Metadata title/author and page count; encrypted PDFs report a password error.
- Single-page / two-page spread auto layout (breakpoint 906 logical px).
- Page-turn slide animation (DearFlip-style curl is a later milestone).
- Navigation: next, previous, go-to-page input, Home/End, arrow keys,
  PageUp/PageDown, Space.
- Zoom in/out/reset (50%–300%), fullscreen (`F` / `F11`), window resize.
- Per-page bitmap cache (LRU, bounded by page count and byte budget) so page
  turns and resizes do not re-render pages or re-copy buffers.

## Layout

- `ui/main.slint` — window, toolbar, book stage, status bar.
- `src/app.rs` — engine/session wiring, page cache, rendering to Slint images.
- `src/main.rs` — bootstrap + shared 16 ms timer.

## Next steps

1. Add background prefetch for adjacent pages and loading indicators.
2. Add TOC panel (backend already exposes outlines) and thumbnail strip.
3. Replace slide transition with a curl/3D page-flip rendering.
4. Improve toolbar/tooltips and fit-width/fit-page zoom modes.
5. Bundle libpdfium and package installers for Windows/macOS/Linux.
