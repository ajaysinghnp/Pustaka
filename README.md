# Pustaka

Pustaka (Indonesian for "library") is a cross-platform, native-first PDF flipbook reader.

The goal is to deliver a complete "book reading" experience on digital devices: realistic page-turning, comfortable reading controls, and an installable native app feel (not a browser-tab-only experience).

> Reference UX target: a DearFlip-style embedded flipbook reading experience (page flip, spread view, navigation, zoom, thumbnails, etc.), adapted for native apps.

## Status

Phase 1 (desktop) scaffold is in place.

- The previous TypeScript/WebGL prototype is preserved on branch: `archive/typescript-webgl-prototype`.
- `master` contains the new Rust workspace + docs.

## Quick start (desktop scaffold)

```bash
# Rust 1.85+ required
cargo run -p pustaka-desktop
```

Opens a built-in demo document so the reader UI and page-turn animation can be
explored before PDFium integration. The Open PDF dialog is wired but real PDFs
report that the PDF engine is not integrated yet (next milestone).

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
│   └── desktop/              # pustaka-platform-desktop: dialogs, paths, recents
├── apps/
│   └── desktop/              # pustaka-desktop: Slint app shell
└── shared/                   # Shared fixtures/design placeholders
```

## License

TBD (decide before first public release; proposed MIT OR Apache-2.0).
