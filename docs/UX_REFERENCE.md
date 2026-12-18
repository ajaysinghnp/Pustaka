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
- Text search with result highlights/navigation.
- Print.
- Rotate view.
- Dark/light UI theme.
- Smooth inertial feel / polished flip shadow/curl.

### Future (Phase 2/3)
- Touch-first gestures (swipe/pinch) for mobile.
- Share/open-with integration.
- Annotations/highlights/bookmarks.
- Cloud/sync (only if product direction changes).

## UX principles

- Reading comfort first: content is primary, controls are secondary.
- Fast open, fast page turn, no jank.
- Native feel per OS (menus/dialogs/shortcuts where appropriate).
- Same mental model across desktop/mobile/web.
