# Pustaka Requirements

## 1. Vision

Build a native, installable PDF flipbook reader that feels like reading a real book on a computer/device. The UX reference is a DearFlip-style flipbook experience (embedded demo as visual/interaction benchmark), but the product is a **native app**, not a web embed.

## 2. Goals

- Deliver a complete, comfortable PDF reading experience with realistic page-flip interaction.
- Run cross-platform with a shared core and platform-specific shells.
- Keep architecture modular so desktop/mobile/web targets do not become a monolith.
- Phase 1: ship a high-quality desktop app for Windows, macOS, and Linux.

## 3. Non-goals (for Phase 1)

- No Electron/Tauri-style webview desktop shell as the primary implementation.
- No PDF file editing/write-back suite: shell-side annotations (persistent text highlights, page comments, freehand ink strokes, and free text boxes) are supported as overlays and stored per document; editing the original PDF stays out of scope.
- No cloud account/sync requirement.
- No DRM system.
- No mobile/web shipping in Phase 1 (only contract readiness).

## 4. Target platforms

| Phase | Target | Status |
|---|---|---|
| Phase 1 | Desktop: Windows, macOS, Linux | Active |
| Phase 2 | Mobile: Android, iOS | Planned |
| Phase 3 | Web (WASM-compatible core + web renderer) | Planned |

## 5. Reference experience (DearFlip-like)

The app should support the core reading experience users expect from a flipbook viewer:

- Open a PDF and view it as a book.
- Realistic page turning animation (forward/backward).
- Single-page and two-page spread modes (auto by viewport/orientation; user override).
- Page navigation controls (next/prev, page number, jump to page, first/last).
- Zoom in/out, fit width, fit page, pinch/scroll zoom (where supported).
- Thumbnail/page preview navigation.
- Table of contents / outline navigation (when PDF provides it).
- Fullscreen reading mode.
- Keyboard shortcuts for desktop.
- Mouse drag/click page turn; touch swipe on touch-capable devices later.
- Smooth rendering and responsive layout.
- Loading/progress state for large PDFs.
- Basic document info (title, pages, current page).

Nice-to-have (Phase 1 if feasible, otherwise Phase 1.x):
- Page flip sound (toggleable).
- Search text within document (implemented, with Ctrl/Cmd+V and right-click Paste in the query box).
- Recent files list.
- Remember last opened page per document and app window position/size across restarts (implemented).
- Text selection/copy, highlight color choice, and recoloring/clearing highlights (implemented).
- Page comments attached to page locations and persisted per document (implemented).
- Freehand drawing and free text boxes over the PDF layer, persisted per document (implemented).
- Image copy and PNG export of the current/clicked PDF page (implemented).
- Presentation mode with annotation visibility, drawing/text tools, and navigation controls (implemented).
- Optional PDF first/last pages rendered as physical hardcovers while preserving the hardcover look (implemented; default off).
- In-app page context menu for rotation, highlights, comments, and drawings/text (implemented).
- Print and common PDF tools (welcome template/placeholder pages present).
- Rotate view (implemented per page).
- Dark/light app chrome.

## 6. Functional requirements

### 6.1 Document
- FR-D1: User can open a local PDF file.
- FR-D2: App validates and shows friendly errors for invalid/corrupt/unsupported files.
- FR-D3: App loads PDF metadata (page count, title when available).
- FR-D4: User can close a document and open another.

### 6.2 Reader / navigation
- FR-R1: User can navigate by next/previous page.
- FR-R2: User can jump to a specific page number.
- FR-R3: User can navigate via thumbnails.
- FR-R4: User can open a sliding TOC/pages drawer from the toolbar; it has Contents and Pages tabs, defaults to Contents when the PDF has a digital outline and Pages otherwise, and Contents entries jump to their topic page or external link.
- FR-R5: Current page / total pages are always visible.
- FR-R6: Page-turn animation reflects direction and progress.
- FR-R7: Users can optionally treat the PDF's first and last pages as the physical hardcovers (default off); the PDF cover is drawn at its natural page rectangle (no zoom/stretch), the generated hardcover overhang, spine, hinge, and edge structure are preserved but their tones blend with the cover page's sampled edge color, and cover pages are skipped in interior navigation.
- FR-R8: Page-turn corner/edge triggers are confined to the empty margins outside a page's text/content bounds so text near page edges remains selectable; pages without text keep the full trigger reach.
- FR-R9: In the open hardcover view (pages inside, only cover edges visible), depth cues live on the exposed cover rim rather than on page content: the raised page block casts soft outward shadows onto the recessed cover tray, the cover board has a fine outer bevel, and its corners show 45-degree mitered turn-ins.
- FR-R10: Internal and external PDF hyperlinks are detected: internal page links jump directly to their destination page, external web/mail links open through the operating system's default handler, and unsafe link actions (local launch/file or script URIs) are ignored. On pages containing links, holding Cmd/Ctrl temporarily suspends the Select tool (including its hover auto-arm), shows a hand cursor over links, and clicks links directly; releasing the modifier restores selection.

### 6.3 View
- FR-V1: Single-page and spread modes are supported.
- FR-V2: Zoom controls: in, out, fit width, fit page, reset.
- FR-V3: Fullscreen mode is supported on desktop.
- FR-V4: Layout responds to window resize.
- FR-V5: Rendering preserves page aspect ratio and readability.
- FR-V6: Presentation mode enters fullscreen, hides reader chrome, keeps page navigation and annotation visibility/tools (including Draw, Highlight, and Text) available, and exits cleanly via Esc/F5 restoring prior fullscreen state.

### 6.4 Platform (desktop Phase 1)
- FR-P1: App runs on Windows, macOS, Linux.
- FR-P2: App uses native file open dialog.
- FR-P3: App is packageable/installable per OS.
- FR-P4: App works offline for local PDFs.
- FR-P5: The app window remembers its screen location and size across restarts.

### 6.5 Annotations and page context (desktop Phase 1.x)
- FR-A1: Right-clicking a page opens an in-app context menu anchored at the click with actions for that clicked page/target; while a text selection is active, a Copy selected text action appears first.
- FR-A2: Users can choose a highlight color before selecting text, recolor an existing highlight, remove one highlight, clear highlights on the clicked page, and clear all highlights in the document.
- FR-A3: A Comment tool attaches comments to a page location; comments persist per document and can be viewed, jumped to, edited, and deleted.
- FR-A4: The welcome Tools launcher lists common PDF tools (split, merge, compress, export/convert, import, and others) that open template/placeholder pages; deeper tool functionality is intentionally deferred.
- FR-A5: Users can draw freehand ink strokes over the PDF layer with selectable ink color/width, rotation-aware rendering, and per-document persistence; drawings can be cleared per page or document.
- FR-A6: Users can place multiline free text boxes over the PDF layer, edit or delete them, choose color/size, and persist them per document.
- FR-A7: Users can copy the current or clicked page image to the clipboard and export it as a lossless PNG file via a native save dialog (rendered page; shell annotations are not flattened).

## 7. Non-functional requirements

- **Performance:** first page visible quickly; page turns feel immediate; no obvious UI freezes during normal navigation.
- **Quality:** stable on common PDFs; graceful fallback when a rendering feature is unsupported.
- **Maintainability:** core logic is isolated and testable without a running UI.
- **Portability:** core API does not depend on desktop-only UI toolkit types.
- **Accessibility:** keyboard navigation, readable controls, sensible focus order (desktop baseline).
- **Security:** treat PDF files as untrusted input; avoid executing embedded scripts; sandbox where possible.
- **Resource use:** avoid excessive memory use; cache rendered pages with limits.

## 8. Architecture requirements

- AR-1: Define a **core contract/API** for document loading, page raster/vector render data, navigation, view state, search, and outline.
- AR-2: Implement a **portable core** that contains PDF + document-state logic.
- AR-3: Implement **platform adapters** for OS services (files, dialogs, persistence, window integration).
- AR-4: Implement **app shells** that consume the core via the contract.
- AR-5: Rendering backend must be swappable behind an interface (software/GPU/platform-specific).
- AR-6: The same core contract must be usable by future mobile and web shells.

## 9. Suggested module boundaries

- `core/` — contracts + portable document/render logic.
- `platform/desktop/` — OS integration for Win/macOS/Linux.
- `apps/desktop/` — desktop UI shell.
- `platform/mobile/`, `apps/mobile/` — future.
- `platform/web/`, `apps/web/` — future.

## 10. Acceptance criteria (Phase 1 MVP)

- A user can install/run the desktop app on Windows/macOS/Linux (or build locally per OS).
- User can open a local PDF.
- User can read in single or two-page spread mode.
- User can flip pages with animation via click/drag and buttons.
- User can jump to a page, zoom, fullscreen, and resize the window without breaking layout.
- User can navigate by thumbnails and TOC when available.
- The app handles a 100+ page PDF without crashing.

## 11. Open questions

- Which native desktop stack will be used for Phase 1 (see `docs/DECISIONS.md` D-001)?
- Which PDF engine provides the best cross-platform/native licensing + rendering quality?
- How will page-flip animation be implemented (pre-rendered textures, shader effect, or UI animation layer)?
- Text selection/copy is implemented; full PDF editing/annotation authoring
  remains a later-phase question.
