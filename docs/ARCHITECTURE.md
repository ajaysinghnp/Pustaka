# Pustaka Architecture

## 1. Design principles

- **Native-first:** installable apps, no Electron/webview shell as the primary desktop runtime.
- **Portable core, thin shells:** document/PDF logic lives in core; OS/UI concerns live in adapters/shells.
- **Contract-first:** shells consume core through a stable API contract.
- **Per-target interfaces:** every target integrates through an explicit interface/binding (desktop API, mobile FFI, web WASM) so targets do not leak into each other.
- **No core drift:** avoid separate divergent core implementations. One portable core + target bindings is the default; a target-specific core is allowed only if a hard platform constraint requires it and it passes the same contract.
- **Swappable rendering:** PDF engine and page-turn/graphics backend are behind interfaces.
- **Phase-aware:** build Phase 1 desktop now; keep contracts compatible with mobile/web later.

## 2. Proposed high-level structure

```text
+-------------------------------------------------------------+
|                        App Shell (UI)                       |
|  apps/desktop (Phase 1) | apps/mobile | apps/web (later)   |
|  - window/layout/controls/input gestures                    |
|  - calls core contract only                                 |
+------------------------------+------------------------------+
                               |
+------------------------------v------------------------------+
|                     Platform Adapters                       |
|  platform/desktop | platform/mobile | platform/web          |
|  - file open/save dialogs, recent files, persistence        |
|  - OS paths, printing, share/open-with integration          |
+------------------------------+------------------------------+
                               |
+------------------------------v------------------------------+
|                Core Contract / Target Interfaces            |
|  core/contracts/                                            |
|  - document lifecycle, page info, render requests           |
|  - navigation state, view state, outline, search            |
|  - events/callbacks                                         |
|  - bindings per target: native API / C FFI / WASM           |
+------------------------------+------------------------------+
                               |
+------------------------------v------------------------------+
|                       Portable Core                         |
|  core/engine/                                               |
|  - PDF loading/parsing/indexing                             |
|  - page rasterization / render output                       |
|  - page cache, text extraction, outline, metadata           |
|  - session state (current page, zoom, mode)                |
+-------------------------------------------------------------+
```

## 3. Layer responsibilities

### 3.1 Core (`core/`)
Owns:
- PDF open/close, validation, metadata.
- Page count, page dimensions, outline/TOC, text extraction/search.
- Rendering pages to a platform-neutral output (e.g., RGBA bitmap buffer + dimensions/scale).
- Page cache and prefetch hints.
- Document session state (current page, zoom, view mode, per-page rotation, and
  optional PDF cover-page mode) as pure state (no UI). The session owns
  hardcover pagination with synthetic front/back covers by default:
  `FrontCover -> interior spreads (0-1, 2-3, ...) -> BackCover`, or single-page
  `FrontCover -> 0 -> 1 -> ... -> BackCover`. Covers own no PDF page and expose
  no visible pages; every PDF page, including the first and last, is interior
  content. When the shell enables `SetPdfCoverPages`, the first and last PDF
  pages become the physical front/back covers and are skipped in interior
  navigation (exposed as `front_cover_page`/`back_cover_page`) while the shell
  preserves its hardcover chrome. Shells render the pages reported as visible
  and build synthetic cover artwork from document metadata when PDF covers are
  off.

Does **not** own:
- Native file dialogs.
- Windowing, menus, OS settings.
- Platform-specific drawing widgets.

### 3.2 Platform adapters (`platform/`)
Owns:
- OS integration behind small interfaces used by shells.
- File picker/open-with paths.
- Persistent settings/recent files storage location.
- Audio output for UI cues (page-turn sound) behind a non-blocking adapter.
- Clipboard (text and page RGBA image), native save dialogs, and
  dependency-free PNG encoding for page image export.
- Per-document persistence stores for shell annotations (highlights, comments,
  freehand strokes, free text boxes) and reading positions.
- Platform capabilities (fullscreen hooks, printing integration later).

### 3.3 App shells (`apps/`)
Owns:
- UI layout and controls (toolbar, thumbnails, TOC panel, status).
- Menu bar declarations and shell shortcuts wired to core/session commands.
- Input mapping (keyboard/mouse/touch) to core commands.
- Page-flip presentation/animation using rendered page images from core.
- Zoom panning (hold-Space hand tool) and per-page rotation presentation,
  including rotated search-highlight overlays and paper-white blank spread
  halves.
- Triggering UI cues (such as the page-turn sound) when an animation starts.
- Document search presentation (search drawer, result list, page jumps, and
  normalized highlight overlays) consumed from the core search contract.
- Shell-side annotation authoring: freehand ink strokes and free text boxes
  drawn/text over the PDF page layer with rotation-aware overlays, ink options,
  and per-document persistence (PDF files stay read-only).
- Image copy/export of the rendered current or clicked page (PNG export
  dialog and OS clipboard image).
- Presentation mode: fullscreen, chrome-hidden stage with a bottom navigation
  and annotation control bar, show/hide annotations, and existing keyboard
  navigation.
- Optional PDF first/last page hardcover rendering that preserves the existing
  hardcover shell artwork and pagination semantics.
- About/shortcuts dialog and product metadata display.
- Packaging/build config for target OS.

## 4. Core contract (initial)

The contract should be defined before implementation. Initial surface:

```text
Document
- open(source) -> DocumentHandle
- close(handle)
- get_metadata(handle) -> { title, page_count, ... }
- get_outline(handle) -> OutlineNode[]
- get_page_info(handle, page_index) -> { width, height }

Render
- render_page(handle, page_index, options) -> RenderedPage
- prefetch_pages(handle, indices, options)
- release_page_cache(handle, policy)

Navigation/View state
- get_state(handle) -> ReaderState
- set_page(handle, page_index)
- next_page/prev_page
- set_view_mode(single|spread_auto|spread_double)
- set_zoom(mode/value)
- rotate_page(page_index, clockwise)

Search (Phase 1.x)
- search(handle, query, options) -> SearchMatch[]
  (page index, text snippet, normalized highlight rects; options include
  match-case and whole-word)

Events
- on_document_loaded
- on_page_changed
- on_render_progress
- on_error
```

Implementation note: the concrete ABI (Rust crate API, C FFI, WASM exports, Dart FFI) is decided in D-001/D-002. The *shape* above is the logical contract.

## 5. Rendering strategy

Phase 1 target behavior:
- Core renders PDF pages to bitmaps at requested scale.
- Shell displays current spread (1 or 2 pages) and animates page turns.
- Flip animation uses pre-rendered current/next page images (not re-rendering PDF every animation frame).
- Cache adjacent pages for smooth navigation.

This keeps PDF rendering cost out of the animation loop and makes the animation layer replaceable per platform.

## 6. Desktop stack (accepted — D-001)

**Accepted (D-001):**
- **Core:** Rust
- **PDF engine:** PDFium (permissive licensing) behind an internal engine trait
- **Desktop UI shell:** Slint (Rust-native, cross-platform desktop, no webview/Electron)
- **Adapters:** Rust platform modules for file dialogs/persistence

Why this fits:
- Single language across core + desktop shell for Phase 1.
- Native compiled binaries for Windows/macOS/Linux.
- No Electron, no webview dependency.
- Core can later expose C FFI/WASM for mobile/web shells.

Alternatives recorded in D-001 (Flutter, Qt/QML, Tauri excluded by constraint).

## 7. Future platform mapping

| Target | Shell | Core integration |
|---|---|---|
| Desktop (Phase 1) | Slint/Rust app | Direct Rust crate API |
| Android (Phase 2) | Kotlin/Compose or Flutter shell | C FFI / JNI bridge |
| iOS (Phase 2) | SwiftUI or Flutter shell | C FFI / Swift bridge |
| Web (Phase 3) | Web UI | WASM build of core + Canvas/WebGL renderer |

## 8. Data & storage

- Local-only in Phase 1.
- Store small app state (recent files, last page, preferences) in OS-appropriate app data dir.
- No telemetry/cloud sync in MVP.

## 9. Testing strategy

- Core: unit tests for state/navigation; integration tests using small fixture PDFs.
- Rendering: golden/smoke tests for representative PDFs (where practical).
- Desktop shell: manual smoke checklist per OS for MVP; automated UI tests later.
- Fixtures: small, licensed/open PDFs in `shared/fixtures/`.

## 10. Risks

- **PDF fidelity/performance:** engine choice matters; isolate behind trait.
- **Page-flip realism:** animation quality can consume time; ship usable flip first, polish incrementally.
- **Cross-platform packaging:** signing/notarization/installer work is OS-specific.
- **Scope creep:** keep Phase 1 to reading experience, not editor features.
