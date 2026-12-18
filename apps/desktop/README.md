# Pustaka Desktop (Phase 1)

Slint-based native desktop shell for Windows, macOS, and Linux.

## Run

```bash
cargo run -p pustaka-desktop
```

Requires Rust 1.85+ (tested with 1.92). Slint is pinned to `=1.18.1` because
newer Slint releases require Rust 1.95+.

## What works in this scaffold

- Built-in 12-page **demo document** (synthetic pages) to exercise the UI.
- Single-page / two-page spread auto layout (breakpoint 906 logical px).
- Page-turn animation (slide-based placeholder; DearFlip-style curl is a later
  milestone).
- Navigation: next, previous, go-to-page input, Home/End, arrow keys,
  PageUp/PageDown, Space.
- Zoom in/out/reset (50%–300%), fullscreen (`F` / `F11`), window resize.
- Native **Open PDF** dialog wired through `pustaka-platform-desktop`.
- Clear error state when opening a real PDF (PDFium is the next milestone).

## Layout

- `ui/main.slint` — window, toolbar, book stage, status bar.
- `src/app.rs` — engine/session wiring, rendering to Slint images, flip timer.
- `src/main.rs` — bootstrap + shared 16 ms timer.

## Next steps

1. Implement a `PdfBackend` using PDFium (`core/engine/src/backend.rs`).
2. Add page caching/prefetch for adjacent pages.
3. Replace slide transition with a curl/3D page-flip rendering.
4. Add thumbnails and TOC panels.
5. Package installers for Windows/macOS/Linux.
