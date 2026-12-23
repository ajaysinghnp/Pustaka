# Roadmap

## Phase 1 — Desktop MVP (active)

**Target:** Windows, macOS, Linux (same codebase, native app).

### Milestone 0 — Foundations
- [x] Confirm D-001 stack (Rust + Slint + PDFium) and licensing. (D-001/D-002 accepted; PDFium licensing/bundling review still pending in D-005.)
- [x] Create desktop app scaffold (`apps/desktop`) and core crate (`core`).
- [x] Define core contract types/API (`core/contracts`).
- [x] Add sample PDF fixtures in `shared/fixtures/` (`demo.pdf`, `rotated.pdf`, `rotated_text.pdf`).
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
- [x] Resize-responsive layout. (Uses preferred window size so the OS can
  resize/maximize; layout adapts to single/spread and toolbar position.)
- [x] Fullscreen mode. (Toolbar label reflects state; `Esc` exits fullscreen.)
- [x] Keyboard shortcuts.
- [x] Native menu bar (File/Edit/View/Go/Help for open/quit, search, zoom,
  fullscreen, sound, page navigation, shortcuts, and About).

### Milestone 3 — Flipbook UX
- [x] Hardcover book presentation (board, spine, page-stack edges, metadata cover plate).
- [x] Synthetic front/back hardcovers built from document metadata, with all PDF
  pages (including first and last) as interior content. Spread sequence
  `FrontCover -> 0-1 -> 2-3 -> ... -> BackCover`; single-page sequence
  `FrontCover -> 0 -> ... -> N-1 -> BackCover`.
- [x] Optional PDF cover-page mode (default off; View menu/Settings persist
  `cover-pages-from-pdf`): first and last PDF pages render inside the existing
  hardcover board/spine/tooling and are skipped in interior navigation.
- [x] Page-flip animation (forward/backward spine-axis paper turn with shading,
  cast shadows, and paper-edge treatment; cover/back-cover transitions rotate
  the full rigid cover plane around the spine hinge with foreshortening,
  perspective scale, board-edge thickness, and edge-on cross-section; curl mesh
  and drag polish pending).
- [x] Corner/side page-turn interaction in two-page mode (open-spread corner
  dog-ears and outer side-edge peel previews + click; resting hardcovers swing
  the whole rigid board plane around the spine; drag pending).
- [x] Dockable toolbar (top/left/right/bottom/floating picker) with grouped
  modern controls and responsive compact mode; default dock is the left
  vertical rail to maximize book scale.
- [x] Per-page rotate left/right tools (toolbar, View menu, `Ctrl/Cmd+[` / `]`)
  with per-page rotation state, rotation-aware rendering/cache, per-side spread
  aspects, and rotated search highlights.
- [x] Hold-Space hand panning while zoomed (grab/grabbing cursor, clamped drag
  offset, Space still turns pages when fit-to-page).
- [x] Paper-white blank leftover page on odd final spreads.
- [x] About/shortcuts dialog with version, license, repository, credits, and
  keyboard reference.
- [x] Up/Down arrow zoom shortcuts (Left/Right/PageUp/PageDown/Space keep page
  navigation).
- [x] Page cache for instant revisits (adjacent-page prefetch pending).
- [x] Page-turn sound with toolbar/`M` toggle and persisted preference.
- [x] Welcome/home page with tools launcher and recent documents (built-in
  sample first; up to four saved recent files; **File > Home** returns to it).
  Tools launcher is a grid of square icon tiles (Flipbook Reader Ready plus
  common PDF tools as Soon tiles: Merge, Split, Compress, Export/Convert,
  Import, OCR/Scan, Organize Pages, Extract Text, Print, Protect/Unlock, Sign
  & Fill, Redact, Watermark, Page Numbers). Selecting a tile shows its
  template/placeholder page inside the recent-documents container.
- [ ] Thumbnail strip/panel.
- [ ] TOC/outline panel (outline data already exposed by core).

### Milestone 4 — Desktop polish & packaging
- [ ] Error handling and loading states.
- [x] Resume last page/document (reading positions persist per document and
  restore across restarts; recent file list is on the home page).
- [x] Remember app window position and size across restarts (stored in
  `preferences.txt`, skipped while fullscreen).
- [ ] App icon/branding.
- [ ] Package/build for Windows/macOS/Linux.
- [ ] Smoke test checklist per OS.

## Phase 1.x — Desktop enhancements
- [x] Text search (document-wide search drawer, match case/whole word, counts, result snippets, page-jump navigation, and normalized highlight overlays).
- [x] Text selection/copy (page text geometry in core, drag selection with caret hit-testing, floating selection actions, native clipboard copy, `Ctrl/Cmd+C`).
- [x] Text highlighting (persistent yellow/green/pink highlight tool, color dropdown on the Highlight icon, selection-bar highlight action, in-place recolor, click/context remove, rotation-aware overlay rendering).
- [x] Toolbar resequenced (open, home, nav, select, highlight, search, rotate, bookmark, zoom/fit, print, fullscreen, comment, sound, comments pane, dock, about); print via Ctrl/Cmd+P + system spooler; Edit-menu Cut/Copy/Paste/Copy Page Text; welcome workspace (File > Open Folder listing between drop box and recents, persisted); compact icon-only tools pane toggle (header button, View menu, Settings); tabbed Settings page (General/Sound/Animation/Experimental) with persisted preferences; pipelined page flips (queued steps chain at flip completion, optional fast flips); physical ribbon page bookmarks persisted per document.
- [x] In-app page context menu anchored at the clicked page point, styled like a native system menu (rotate clicked page, recolor/remove highlight, clear page/all highlights, add/edit/delete comment); right-clicking the Highlight icon opens an anchored highlight-color picker; hover tooltips on toolbar icons, tool tiles, swatches, and comment pins.
- [x] Page comments tool with persistent per-document comments (`comments.txt`), numbered page pins, comments panel with jump/edit/delete, and multiline editor dialog.
- [x] Explicit individual page rotation picker (left/right pages separately; status/menu/keyboard parity).
- [x] Welcome template/placeholder pages for common PDF tools (Merge, Split, Compress, Import PDF, Export PDF/Convert, OCR/Scan, Organize Pages, Extract Text, Print, Protect, Sign & Fill, Redact, Watermark, Page Numbers).
- [x] Print (in-app cross-OS preview dialog with page ranges + system spooler; placeholder template page still listed under Tools).
- [x] Rotate view (per-page rotate left/right; document-wide view rotation remains a core action).
- [x] Freehand drawing over the PDF page layer (Draw tool, ink colors/widths, rotation-aware overlays, per-document `strokes.txt` persistence, clear page/document).
- [x] Free text annotations over the PDF page layer (Text tool, multiline editor with edit/delete, ink color/size, rotation-aware overlays, per-document `text-annotations.txt` persistence, clear page/document).
- [x] Image copy/export: Edit > Copy Page Image to the OS clipboard and File/context Export Page as PNG via a native save dialog and dependency-free PNG encoder (rendered PDF page; overlays not flattened).
- [x] Presentation mode (F5/View/Settings): fullscreen chrome-hidden stage, bottom prev/next + page label + show/hide annotations + Draw/Text + Exit bar, annotation visibility gating, Esc restore.
- [ ] Dark/light theme.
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
