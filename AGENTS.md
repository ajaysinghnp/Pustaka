# AGENTS.md

Guidance for coding agents working in this repository.

## Project

**Pustaka** is a native-first, cross-platform PDF flipbook reader. The reference UX is a DearFlip-style book reading experience (realistic page turns, spread view, reader controls), delivered as installable apps.

## Current phase

- **Phase 1 (active target): Desktop** — Windows, macOS, Linux from the same codebase.
- Phase 2: Mobile (Android/iOS).
- Phase 3: Web.

Do not build mobile/web app shells until Phase 1 desktop core contracts are stable, unless explicitly asked.

## Non-negotiables

- **Native-first:** prefer native/runtime-light solutions over Electron. Phase 1 desktop must not introduce Electron.
- **No monolith:** keep PDF/document logic, rendering, and platform UI separated by clear interfaces.
- **Contract-first:** define/extend the core API contract before implementing platform-specific behavior.
- **Cross-platform parity:** features added to desktop should be designed against the shared contract so mobile/web can reuse them.
- **Keep it simple:** do not add abstractions, dependencies, or services that are not required for the current phase.

## Repository map

- `docs/` — requirements, architecture, roadmap, decisions (source of truth).
- `core/` — portable core implementation(s) and API contracts.
- `platform/` — platform adapters/integration (filesystem, windowing, native dialogs, etc.).
- `apps/` — installable app shells per target.
- `shared/` — fixtures, design tokens, test PDFs, shared assets.

## Working rules

1. **Read before changing.** Check `docs/REQUIREMENTS.md`, `docs/ARCHITECTURE.md`, and `docs/DECISIONS.md` before coding.
2. **Small, verifiable changes.** Prefer thin vertical slices that can be built/run.
3. **Don't break the contract.** If a core API changes, update docs and all affected adapters.
4. **No speculative platform code.** Only scaffold what the active task needs.
5. **Preserve user work.** Do not revert unrelated changes.
6. **Prefer native dependencies cautiously.** Evaluate license, binary size, and cross-platform build impact.
7. **Tests/fixtures.** Put sample PDFs and fixtures in `shared/fixtures/`; do not commit large proprietary PDFs.

## When implementing

- Confirm the target phase/OS.
- Identify which layer owns the change: `core`, `platform`, or `apps`.
- Update the relevant doc when behavior or decisions change.
- Run the smallest relevant build/test for the touched component.
- Document any manual OS-specific verification steps in the PR/commit notes.

## Architecture guardrails

- Core exposes a stable API (document lifecycle, page render data, navigation state including optional PDF cover-page pagination, search, bookmarks, metadata, shell annotation contract types).
- Platform layers own OS concerns (file open dialogs, recent files, PNG export/clipboard, printing hooks, persistence stores, window chrome integration).
- PDF files stay read-only: shell annotations (highlights, comments, freehand strokes, free text) are overlays persisted per document by platform stores, never written into the PDF.
- UI shells own layout/controls, annotation authoring overlays, image copy/export, presentation mode, and hardcover chrome (including PDF page covers) but not PDF parsing logic.
- Rendering backend may be platform-specific behind a common renderer interface.

## Style

- Keep docs concise and factual.
- Prefer Markdown with clear headings and checklists.
- Use ADR-style entries in `docs/DECISIONS.md` for meaningful choices.
