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
- Reopen last document/page and remember app window position/size across
  restarts (desktop implemented).
- Text search with result highlights/navigation (desktop implemented).
- Text selection/copy and persistent text highlighting with color choice,
  recoloring, and page/document clearing (desktop implemented).
- Page comments anchored to page locations, persisted per document, with pin
  markers, comment list, edit, delete, and jump-to-page (desktop implemented).
- In-app page context menu for rotation, highlights, and comments (desktop
  implemented).
- Print the open document through the in-app cross-OS print dialog with page
  preview and page-range selection (toolbar print icon, File > Print,
  Ctrl/Cmd+P) and common PDF tools (welcome template/placeholder pages present,
  including split, merge, compress, export/convert, and import).
- Rotate view (explicit individual per-page rotation picker implemented).
- Dark/light UI theme.
- Smooth inertial feel / polished flip shadow/curl.

### Future (Phase 2/3)
- Touch-first gestures (swipe/pinch) for mobile.
- Share/open-with integration.
- Annotations/highlights/bookmarks.
- Cloud/sync (only if product direction changes).

## Hardcover reading details

- By default the book starts and ends on synthetic hardcovers built from
  document metadata (title, author, page count), not PDF content. In two-page
  mode the sequence is `FrontCover -> 0-1 -> 2-3 -> ... -> BackCover`; an odd
  page count ends with the last page alone before the back cover. Single-page
  mode is `FrontCover -> 0 -> 1 -> ... -> N-1 -> BackCover`. Every PDF page,
  including the first and last, appears inside the book. The back cover mirrors
  its spine to the right.
- Optional PDF cover mode (**View > Use PDF First & Last Pages as Covers**,
  Settings, default off): when toggled on, the PDF's first and last pages are
  printed onto the existing front/back hardcover boards instead of metadata
  covers, preserving the leather board, spine strip/bands, gold tooling,
  sheen, edge thickness, and page aspect. Cover pages are skipped in interior
  spread/single navigation; toggling off restores synthetic metadata covers.
- A visible center gutter/binding anchors open spreads.
- Paper page turns cast soft shadows on the pages underneath, show a thin
  edge-on paper ribbon at the midpoint, and expose a preview sliver of the page
  beneath at the outer edge.
- Hardcovers behave as rigid planes rotating around the spine hinge:
  opening/closing rotates the entire cover plane around its binding edge with
  width foreshortening, a slight perspective height change, moving board-edge
  thickness, hinge shading, and cast shadow, without paper curl or dog-ear
  flipping. By default cover faces use the same metadata plate as the closed
  shell, so the cover never shows PDF page artwork; with PDF cover mode on,
  the tooling and spine falloff are layered over the PDF cover page image.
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
  (primary actions, page navigation, zoom, text tools, and view/window controls
  including the rotate picker) with hover tooltips naming each action and
  shortcut. It adapts at narrower widths and keeps all
  top/left/right/bottom/floating dock positions; the default is the left
  vertical dock, which preserves vertical space for a larger book scale and
  keeps the right edge clear for search.
- Explicit per-page rotation: the rotate toolbar button opens a picker listing
  the visible page(s) separately (left and right page in a spread) with
  rotate-left/right actions for each, so pages can be rotated individually.
  Rotation is stored per page so each page keeps its own orientation while
  navigating. **View** menu entries mirror the picker; `Ctrl/Cmd+[` /
  `Ctrl/Cmd+]` rotate the current/left page and `Ctrl/Cmd+Shift+[` /
  `Ctrl/Cmd+Shift+]` rotate the right page. Search highlights, saved highlights,
  and selections rotate with their page. An odd final spread page leaves a
  paper-white blank half matching PDF paper rather than a dark background.
- Text selection/copy and highlighting: the toolbar Select tool switches page
  drags to text selection (blue marker-like overlay) with a floating action
  bar for Copy,
  Highlight, Clear, and yellow/green/pink color swatches (`Ctrl/Cmd+C` copies,
  `Esc` clears). Highlight color is chosen up front via the Highlight toolbar
  button's dropdown (chevron / right-click; no always-visible toolbar
  swatches). The Highlight
  tool drags text directly into a color highlight; clicking an existing
  highlight removes it, and right-clicking a highlight recolors or removes it.
  Right-clicking the Highlight toolbar icon (or its corner chevron) opens a
  small color picker menu (yellow/green/pink, check mark on the active
  color) anchored to the icon.
  Highlights persist per document and follow page rotation, and are drawn as
  borderless semi-transparent marker fills rather than outlined boxes.
- In-app page context menu: right-clicking a page opens a native-style menu
  at the click for that page/target (flat translucent card, plain text rows
  with accent-blue hover, separators) with actions to rotate the clicked page
  left/right, set or recolor highlight color, remove the clicked highlight,
  clear highlights on that page, clear all document highlights, add/edit/delete
  a comment at that point, edit/delete a selected text note, Add text here…,
  clear drawings/text on that page or in the document, copy the page image, and
  export the page as PNG. The menu stays open even when nothing is selected or
  the hover-armed Select tool crosses off the page to reach it, and dismisses
  on an outside click, Esc, or an explicit action.
- Hover tooltips: every toolbar icon, tool tile, highlight swatch, pane
  toggle, and comment pin shows a tooltip on hover (tool tiles show the tool
  description, comment pins show a preview of the comment text). Tooltips sit
  after their interactive touch surface so hover routing reaches them.
- Page comments: the Comment tool attaches comments at a clicked page location
  (or right-click > Add comment here), shown as numbered pins. Clicking a pin
  opens a multiline editor; the comments panel lists all comments for the
  document with Go/Edit/Delete actions. Comments persist per document in
  `comments.txt` and follow page rotation.
- Drawing over the PDF: the Draw tool (toolbar, Edit menu, presentation bar)
  turns page drags into freehand ink strokes over the PDF layer. A floating
  ink bar offers black/red/blue/green ink and thin/medium/thick widths plus
  Done. Strokes follow per-page rotation, render as rounded `Path` strokes
  above the page, and persist per document in `strokes.txt`.
- Text over the PDF: the Text tool (toolbar, Edit menu, presentation bar)
  places text at a clicked page point (or right-click > Add text here…),
  opening a multiline editor dialog with Save/Cancel/Delete. Text is rendered
  borderless and auto-fit to its content (no fixed box). Clicking a text note
  selects it and dragging moves it with a local preview until release (then
  saved); the page context menu on the note offers Edit/Delete. Text uses the
  ink color/size options, follows page rotation, and persists per document in
  `text-annotations.txt`. **Edit** and the page context menu can clear
  drawings/text on the current page or the whole document.
- Presentation mode: `F5`, View menu, Settings, or the toolbar presentation
  button starts a clean fullscreen stage with toolbar, search, comments,
  status, and welcome chrome hidden. A bottom control bar offers
  previous/next, page label, Show/Hide annotations (saved highlights, comments,
  drawings, and text), Draw/Text tool toggles, Clear page annotations,
  Undo/Redo, and Exit. Existing keyboard navigation keeps working; `Esc` or
  `F5` exits and restores the prior fullscreen state.
- Page image copy/export: **Edit > Copy Page Image** copies the rendered
  current page to the clipboard; **File > Export Page as PNG…** and the page
  context menu export the current/clicked page through a native save dialog as
  a lossless PNG at the page rotation. Shell annotations are separate overlays
  and are not flattened into these images.
- Welcome page: the header has an icon-only About button (tooltip on hover);
  the Recent documents panel starts with a rounded dashed drag-and-drop box
  ("Drag & drop a PDF here · or click to browse") that brightens and thickens
  its dashes while a file hovers — dropping a PDF opens it, clicking opens the
  file selector. The compact tools pane uses 40×40 icon tiles and a matching
  40×40 pane toggle aligned to the same left column (70px pane with an exact
  40px content width and a 40px compact header). The native **Tools** menu lists every tool; choosing one
  leaves the reader for the welcome page and shows its placeholder, while the
  ready Flipbook Reader entry returns to the recent-documents page without
  opening a file dialog. Tools behave like tabs: selecting the active tool
  keeps it selected.
- Toolbar order: open, home, select, highlight, search, rotate, bookmark,
  comment, draw, text, undo, redo, zoom in/out + fit, print, presentation,
  fullscreen, PDF covers, page navigation, sound, comments pane, dock position,
  about. Prev/Next stay enabled during flip animations: rapid navigation queues
  flips that chain without gaps.
- Hover Select tool: hovering the page block arms Select in reading mode and
  leaving disarms it, except while text is selected or the page context menu is
  open so the floating bar and menu stay reachable across the gap outside the
  page. The corner/edge flip trigger zones stay above the selection surface, so
  they keep their hover fold/lift preview and click-to-flip behavior while
  Select or Highlight is armed.
- Annotation undo/redo: drawings, text notes (add/edit/drag/delete/clear), and
  highlights (apply/recolor/remove/clear) keep a 100-step undo/redo history per
  document. **Edit > Undo/Redo**, toolbar buttons, and Ctrl/Cmd+Z,
  Ctrl/Cmd+Shift+Z / Ctrl/Cmd+Y are available; undo/redo buttons also appear
  in the selection floating bar, ink/text bar, and presentation bar.
- Print dialog: Print / Ctrl/Cmd+P opens an in-app cross-OS preview dialog
  with prev/next page stepping and All pages / Current page / Custom range
  options, then sends the job to the system default printer (CUPS lp with
  page-ranges on macOS/Linux, Windows print verb for whole documents).
- Physical bookmarks: the toolbar bookmark button (Ctrl/Cmd+B) or the page
  context menu toggles a ribbon bookmark on the current/clicked page,
  rendered as a notched ribbon hanging from the top edge and persisted per
  document in `bookmarks.txt`.
- Edit menu: Undo/Redo, Find in Document, Cut (copy selection + clear it; PDF
  content is read-only), Copy, Paste PDF Path (opens the PDF whose path is on
  the clipboard), Copy Page Text, Copy Page Image, Draw on Page / Add Text to
  Page, and Clear Drawings & Text on This Page / Clear All Drawings & Text
  mirror the Ctrl/Cmd+X/C/V shortcuts. **File** also offers Export Page as PNG….
- Settings page: the **Settings** menu (Ctrl/Cmd+,) opens a tabbed settings
  page (General: toolbar position, compact tools pane, PDF first/last pages as
  covers, start/exit presentation; Sound: mute + volume; Animation: fast flips;
  Experimental: future MCP toggle placeholder). Settings persist in
  `preferences.txt`.
- Page-turn sound volume: adjustable in the About dialog (slider, percent),
  persisted in `preferences.txt` (`sound-volume`, default 70%); the toolbar
  sound button still mutes/unmutes.
- Window location memory: the desktop app reopens at its previous screen
  position and size (unless it exited fullscreen), persisted in
  `preferences.txt`.
- Resume: each document's last stable location (spread/page/cover) is saved and
  restored on reopen, including after restarting the app.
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
  `←`/`→`, PageUp/PageDown, Space, and Home/End keep page navigation. `F5`
  toggles presentation mode; `Esc` closes the text/comment editor or exits
  presentation/fullscreen.
- The initial screen is a welcome/home page with a scrollable tools list
  (Flipbook Reader ready now; common PDF tools such as Merge, Split, Compress,
  Import PDF, Export/Convert, OCR/Scan, Organize Pages, Extract Text, Print,
  Protect, Sign & Fill, Redact, Watermark, and Page Numbers open prepared
  template/placeholder pages with planned capabilities) and recent documents. The built-in sample PDF is
  always the first recent entry; clicking any recent entry or **Open PDF** opens
  the document. **File > Home** returns to this page.

## UX principles

- Reading comfort first: content is primary, controls are secondary.
- Fast open, fast page turn, no jank.
- Native feel per OS (menus/dialogs/shortcuts where appropriate).
- Same mental model across desktop/mobile/web.
