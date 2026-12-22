# UX Reference

## Visual/interaction benchmark

Primary reference: DearFlip embedded flipbook example (https://dearflip.com/pdf-embed-flipbook-example/).

We are not cloning DearFlip; we are using it as the experience benchmark for a native app.

## Expected reader experience

### Must-have (Phase 1 MVP)
- Book-like viewport with page/spread display.
- Realistic page-turn animation (forward/backward).
- Click/tap edges or controls to turn pages.
- Drag gesture to flip pages.
- Next/previous buttons.
- Page indicator (`current / total`) and jump-to-page input.
- Single page and two-page spread modes (auto + manual toggle).
- Zoom in/out, fit width, fit page.
- Thumbnail navigation panel.
- Table of contents panel when PDF outline exists.
- Fullscreen mode.
- Responsive layout on window resize.
- Keyboard shortcuts (arrows/page up/down/home/end, +/- zoom, F fullscreen, Esc exit).
- Loading indicator for document/page rendering.
- Clear error state for invalid PDFs.

### Should-have (Phase 1.x)
- Page-turn sound (on/off, persisted).
- Recent files.
- Reopen last document/page.
- Text search with result highlights/navigation (desktop implemented).
- Print.
- Rotate view (per-page left/right rotation implemented).
- Dark/light UI theme.
- Smooth inertial feel / polished flip shadow/curl.

### Future (Phase 2/3)
- Touch-first gestures (swipe/pinch) for mobile.
- Share/open-with integration.
- Annotations/highlights/bookmarks.
- Cloud/sync (only if product direction changes).

## Hardcover reading details

- The book starts and ends on synthetic hardcovers built from document
  metadata (title, author, page count), not PDF content. In two-page mode the
  sequence is `FrontCover -> 0-1 -> 2-3 -> ... -> BackCover`; an odd page count
  ends with the last page alone before the back cover. Single-page mode is
  `FrontCover -> 0 -> 1 -> ... -> N-1 -> BackCover`. Every PDF page, including
  the first and last, appears inside the book. The back cover mirrors its spine
  to the right.
- A visible center gutter/binding anchors open spreads.
- Paper page turns cast soft shadows on the pages underneath, show a thin
  edge-on paper ribbon at the midpoint, and expose a preview sliver of the page
  beneath at the outer edge.
- Hardcovers behave as rigid planes rotating around the spine hinge:
  opening/closing rotates the entire cover plane around its binding edge with
  width foreshortening, a slight perspective height change, moving board-edge
  thickness, hinge shading, and cast shadow, without paper curl or dog-ear
  flipping. Cover faces use the same metadata plate as the closed shell, so
  the cover never shows PDF page artwork.
- On open spreads, hovering a page corner shows a dog-ear paper fold trigger
  and hovering an outer side edge peels a paper slice to preview the adjacent
  page. At the first or last spread, the adjacent page is a synthetic cover, so
  the preview shows a cover-colored sliver rather than an empty page.
- On a resting hardcover, the closed book is rendered as a separate rigid
  cover shell over an inside page block; hovering any corner/side swings the
  whole rigid board plane around the spine (shell, spine, tooling, and metadata
  plate together, with perspective shading and free-edge thickness) and reveals
  the actual first interior page (front cover) or last interior page (back
  cover) beneath. After the cover opens, pages behave as normal. All triggers
  are clickable.
- Closed cover/back-cover states keep the page block slim rather than showing
  a thick stack of pages behind the cover.
- Starting a turn plays a short paper-foley swish, randomly chosen from a small
  set of natural recordings so consecutive turns vary. The toolbar shows
  **Sound**/**Muted** (and `M` toggles it); the preference persists across
  launches and the app stays quiet if no audio output is available.
- Desktop provides a native menu bar with **File** (Open PDF, Home, Quit),
  **Edit** (Find in Document, Find Next/Previous, Close Search), **View**
  (zoom, fullscreen, page-turn sound), **Go** (first/previous/next/last page),
  and **Help** (Keyboard Shortcuts, About Pustaka), complementing toolbar,
  keyboard, and page-area controls.
- The toolbar is organized into compact grouped pills of icon-only controls
  (primary actions, page navigation, zoom, and view/window controls including
  rotate left/right) with hover tooltips naming each action and shortcut. It
  adapts at narrower widths and keeps all top/left/right/bottom/floating dock
  positions; the default is the left vertical dock, which preserves vertical
  space for a larger book scale and keeps the right edge clear for search.
- Per-page rotation: rotate left/right applies ±90° to the currently visible
  page (both pages in a spread), stored per page so each page keeps its own
  orientation while navigating. Toolbar buttons, **View** menu entries, and
  `Ctrl/Cmd+[` / `Ctrl/Cmd+]` are available; search highlights rotate with
  their page. An odd final spread page leaves a paper-white blank half matching
  PDF paper rather than a dark background.
- Zoom panning: when zoomed in, holding Space changes the stage cursor to a
  grab hand; dragging pans the book within its scaled bounds (grabbing cursor
  while dragging). Releasing Space restores the normal cursor. When not zoomed,
  Space keeps its next-page shortcut.
- Document search opens a right-side drawer (`Ctrl/Cmd+F`, toolbar **Find**, or
  **Edit > Find in Document**) with a query field, match-case/whole-word
  options, match count, previous/next navigation (`F3`/`Shift+F3`), and
  clickable snippet results. Choosing a result jumps directly to that page.
  Matches are highlighted on visible pages (active match stronger), hidden
  during flips/covers, and navigation cancels an active flip.
- An **About** dialog (toolbar, welcome page, or **Help > About Pustaka**) shows
  app version, license, repository, credits, and keyboard shortcuts.
- Keyboard zoom: `↑` zooms in, `↓` zooms out (alongside `+`/`-`/`0`), while
  `←`/`→`, PageUp/PageDown, Space, and Home/End keep page navigation.
- The initial screen is a welcome/home page with a tools list (Flipbook Reader
  ready now; future PDF tools load their own separate pages) and recent
  documents. The built-in sample PDF is always the first recent entry; clicking
  any recent entry or **Open PDF** opens the document. **File > Home** returns
  to this page.

## UX principles

- Reading comfort first: content is primary, controls are secondary.
- Fast open, fast page turn, no jank.
- Native feel per OS (menus/dialogs/shortcuts where appropriate).
- Same mental model across desktop/mobile/web.
