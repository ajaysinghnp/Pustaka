# Agent Workflow

## Purpose

This file tells coding agents how to work in Pustaka without turning the repo into a mess.

## Default workflow

1. **Read context**
   - `AGENTS.md`
   - `docs/REQUIREMENTS.md`
   - `docs/ARCHITECTURE.md`
   - `docs/DECISIONS.md`
   - `docs/ROADMAP.md`

2. **Confirm scope**
   - Is the task Phase 1 desktop?
   - Which layer owns it (`core/`, `platform/`, `apps/`, `docs/`)?
   - Is the core contract affected?

3. **Plan minimally**
   - Make the smallest vertical slice.
   - Do not scaffold unused mobile/web/Electron code.

4. **Implement**
   - Contract first if API changes.
   - Keep PDF logic out of UI.
   - Keep OS-specific code in platform adapters.

5. **Verify**
   - Run targeted build/tests for the touched component.
   - Before committing run `cargo fmt --all`, `cargo test --workspace`, and
     `cargo clippy --workspace --all-targets` (or the smallest relevant subset
     for a small change) and fix regressions.
   - If manual OS verification is needed (e.g. native dialogs, clipboard,
     presentation fullscreen), note it in commit/PR notes.

6. **Update docs**
   - Update requirements/architecture/decisions when behavior or direction changes.

## Phase rules

- **Phase 1 active:** desktop only (Windows/macOS/Linux).
- **No Electron.**
- **No mobile/web shells** until core contract is stable.

## Definition of done (for a feature slice)

- Code builds for the targeted platform/component.
- Core contract/docs updated if changed (including `docs/CORE_CONTRACT.md`,
  `docs/DECISIONS.md`, roadmap, READMEs, and agent files when behavior or
  workflow changes).
- No unrelated files modified.
- Basic happy-path verified with tests/build/clippy.
- Known limitations documented (e.g. annotations stored as shell overlays and
  not flattened into PNG exports yet).

## Commit guidance

- Use clear, scoped commits.
- Prefer separate commits for docs, core contract, platform adapter, and app shell when practical.
- Do not commit large binaries or proprietary PDFs.
