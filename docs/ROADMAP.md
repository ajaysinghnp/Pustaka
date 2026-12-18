# Roadmap

## Phase 1 — Desktop MVP (active)

**Target:** Windows, macOS, Linux (same codebase, native app).

### Milestone 0 — Foundations
- [x] Confirm D-001 stack (Rust + Slint + PDFium) and licensing. (D-001/D-002 accepted; PDFium licensing/bundling review still pending in D-005.)
- [x] Create desktop app scaffold (`apps/desktop`) and core crate (`core`).
- [x] Define core contract types/API (`core/contracts`).
- [ ] Add sample PDF fixtures in `shared/fixtures/`.
- [ ] Integrate PDFium backend (`PdfBackend` implementation) and verify per-OS bundling.

### Milestone 1 — Open and render
- [ ] Open local PDF via native file dialog.
- [ ] Load metadata and page count.
- [ ] Render current page as image.
- [ ] Basic viewer window with status.

### Milestone 2 — Reader experience
- [ ] Next/previous/jump-to-page navigation.
- [ ] Single-page and two-page spread modes.
- [ ] Zoom in/out/fit width/fit page.
- [ ] Resize-responsive layout.
- [ ] Fullscreen mode.
- [ ] Keyboard shortcuts.

### Milestone 3 — Flipbook UX
- [ ] Page-flip animation (forward/backward).
- [ ] Click/drag page-turn interaction.
- [ ] Page prefetch/cache for smooth turns.
- [ ] Thumbnail strip/panel.
- [ ] TOC/outline panel (when available).

### Milestone 4 — Desktop polish & packaging
- [ ] Error handling and loading states.
- [ ] Recent files + last page restore.
- [ ] App icon/branding.
- [ ] Package/build for Windows/macOS/Linux.
- [ ] Smoke test checklist per OS.

## Phase 1.x — Desktop enhancements
- [ ] Text search.
- [ ] Page flip sound (toggle).
- [ ] Print.
- [ ] Rotate view.
- [ ] Dark/light theme.
- [ ] Text selection/copy (if engine supports cleanly).
- [ ] Accessibility pass.

## Phase 2 — Mobile
- [ ] Stabilize core contract from Phase 1.
- [ ] Add C FFI bindings for core.
- [ ] Android app shell.
- [ ] iOS app shell.
- [ ] Touch gestures, mobile layout, share/open-with.

## Phase 3 — Web
- [ ] WASM build of core.
- [ ] Web renderer/shell.
- [ ] Browser file open / drag-drop.
- [ ] Deployable web demo.

## Cross-cutting backlog
- [ ] Performance benchmarks for large PDFs.
- [ ] Contract conformance tests.
- [ ] Security hardening for untrusted PDFs.
- [ ] CI build matrix (Win/macOS/Linux).
