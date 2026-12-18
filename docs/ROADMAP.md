# Roadmap

## Phase 1 — Desktop MVP (active)

**Target:** Windows, macOS, Linux (same codebase, native app).

### Milestone 0 — Foundations
- [x] Confirm D-001 stack (Rust + Slint + PDFium) and licensing. (D-001/D-002 accepted; PDFium licensing/bundling review still pending in D-005.)
- [x] Create desktop app scaffold (`apps/desktop`) and core crate (`core`).
- [x] Define core contract types/API (`core/contracts`).
- [x] Add sample PDF fixtures in `shared/fixtures/` (`demo.pdf`, `rotated.pdf`).
- [x] Integrate PDFium backend (`PdfBackend` implementation) and verify macOS library loading. Cross-OS packaging/bundling still pending.

### Milestone 1 — Open and render
- [x] Open local PDF via native file dialog.
- [x] Load metadata and page count.
- [x] Render current page as image.
- [x] Basic viewer window with status.

### Milestone 2 — Reader experience
- [x] Next/previous/jump-to-page navigation.
- [x] Single-page and two-page spread modes.
- [ ] Zoom in/out/fit width/fit page. (In/out/reset work; FitWidth explicit mode pending.)
- [x] Resize-responsive layout.
- [x] Fullscreen mode.
- [x] Keyboard shortcuts.

### Milestone 3 — Flipbook UX
- [ ] Page-flip animation (forward/backward). (Slide placeholder exists; curl/3D pending.)
- [ ] Click/drag page-turn interaction.
- [x] Page cache for instant revisits (adjacent-page prefetch pending).
- [ ] Thumbnail strip/panel.
- [ ] TOC/outline panel (outline data already exposed by core).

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
