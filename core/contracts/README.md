# Core Contract

This directory defines the **stable Pustaka core contract** (API surface + data models) that every app shell/binding must use.

## Purpose

- Keep desktop/mobile/web shells consistent.
- Prevent PDF logic from leaking into UI/platform code.
- Allow target-specific bindings (Rust API, C FFI, WASM) without changing behavior.

## Contract areas (initial)

- **Document lifecycle:** open, close, metadata.
- **Page info:** page count, dimensions, outline/TOC.
- **Rendering:** render page(s) at scale to a bitmap/buffer; prefetch/release cache.
- **Reader state:** current page, view mode (single/spread), zoom/fit, rotation.
- **Navigation commands:** next/prev/jump.
- **Search:** query + results (phase-gated).
- **Events/errors:** load progress, page changed, render ready, failures.

## Rules

- Types must be platform-agnostic.
- No UI toolkit types.
- No filesystem/dialog types.
- Changes require doc + adapter/shell updates (see `AGENTS.md`).
