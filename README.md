# Pustaka

Pustaka is a cross-platform, native-first PDF flipbook reader. The name comes from Sanskrit *pustaka* ("book" or "library"), and is also used in Indonesian.

The goal is to deliver a complete "book reading" experience on digital devices: realistic page-turning, comfortable reading controls, and an installable native app feel (not a browser-tab-only experience).

> Reference UX target: a DearFlip-style embedded flipbook reading experience (page flip, spread view, navigation, zoom, thumbnails, etc.), adapted for native apps.

## Status

Phase 1 (desktop) scaffold is in place.

- The previous TypeScript/WebGL prototype is preserved on branch: `archive/typescript-webgl-prototype`.
- `master` contains the new Rust workspace + docs.

## Quick start (desktop)

```bash
# Rust 1.85+ required
./scripts/fetch-pdfium.sh   # downloads libpdfium into shared/vendor (once)
cargo run -p pustaka-desktop
```

On first launch the app opens a welcome page with the available tools and a
recent-documents list. The built-in sample (`shared/fixtures/demo.pdf`) is always
the first recent item; clicking it or any recent entry opens the document. Use
**Open PDF** in the welcome page or the File menu to read local PDF files (loaded
with PDFium). Documents open on a synthetic hardcover built from metadata
(title, author, page count); all PDF pages, including the first and last, are
inside the book, with an optional persisted **Use PDF First & Last Pages as
Covers** toggle (default off) that prints the PDF's first/last pages onto the
existing hardcover shell while skipping them in interior navigation. The reader
remembers the last reading location per document and reopens there, including
across restarts; the app window also reopens at its remembered screen position
and size. The desktop shell also includes document-wide text search with
highlighted matches and snippets (`Ctrl/Cmd+F`), drag text selection with copy
(`Ctrl/Cmd+C`) and persistent yellow/green/pink highlights (choose a color
before selecting, recolor/remove existing highlights, or clear page/document
highlights), an in-app page context menu, a Comment tool with persisted
per-document comments, Draw and Text tools for freehand ink strokes and
multiline text boxes over the PDF layer (persisted per document in
`strokes.txt` and `text-annotations.txt`), Copy Page Image / Export Page as
PNG, presentation mode (`F5`) with show/hide annotations and drawing/text
controls, an explicit per-page rotation picker, a grouped icon-only dockable
toolbar (defaulting to a left vertical dock) with hover tooltips, hold-Space
drag panning while zoomed, an About/shortcuts dialog, and `↑`/`↓` zoom
shortcuts. The welcome page lists the ready Flipbook Reader plus placeholder
template pages for common PDF tools (including split, merge, compress,
export/convert, and import).

`libpdfium` is loaded dynamically at runtime. The app checks `PDFIUM_LIB_PATH`,
then the executable directory, then the development `shared/vendor/pdfium/` folder.
See [`apps/desktop/README.md`](apps/desktop/README.md) for details.

Run tests:

```bash
cargo test --workspace
```

## Product direction

- **Native-first, cross-platform**: installable apps with platform-appropriate packaging.
- **Shared core, thin shells**: a portable Rust core exposes stable APIs; platform apps are wrappers/shells around it.
- **No monolith**: avoid one codebase that mixes platform UI, rendering, and PDF logic in an unmaintainable way.

## Delivery phases (high level)

1. **Phase 1 (now): Desktop (Windows, macOS, Linux)**
   - Same codebase, cross-OS outputs.
   - Local PDF opening and full reading experience.
2. **Phase 2: Mobile (Android, iOS)**
   - Native mobile shells sharing the same core contracts.
3. **Phase 3: Web**
   - Web app using the portable core (WASM) and web renderer.

See:
- [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md)
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- [`docs/CORE_CONTRACT.md`](docs/CORE_CONTRACT.md)
- [`docs/ROADMAP.md`](docs/ROADMAP.md)
- [`docs/DECISIONS.md`](docs/DECISIONS.md)
- [`AGENTS.md`](AGENTS.md)

## Repository layout

```text
.
├── AGENTS.md                 # Agent/contributor working rules for this repo
├── Cargo.toml                # Rust workspace
├── docs/                     # Product, architecture, roadmap, decisions
├── core/
│   ├── contracts/            # pustaka-contract: stable logical API
│   └── engine/               # pustaka-engine: backend boundary, engine, session
├── platform/
│   └── desktop/              # pustaka-platform-desktop: dialogs, paths, recents, positions, highlights, comments, strokes/text notes, image export, clipboard, sound, prefs
├── apps/
│   └── desktop/              # pustaka-desktop: Slint app shell
├── scripts/
│   └── fetch-pdfium.sh       # fetch platform libpdfium for development
└── shared/                   # Fixtures, sound/design assets, vendored libs (ignored)
```

## License

Proposed `MIT OR Apache-2.0` (recorded in workspace Cargo metadata; final decision tracked in `docs/DECISIONS.md` D-005).
