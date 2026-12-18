# Core

Portable Pustaka core.

## Crates

- `contracts/` (`pustaka-contract`) — stable logical API/types shared by every target.
- `engine/` (`pustaka-engine`) — portable implementation:
  - `backend.rs`: `PdfBackend` boundary + built-in `DemoBackend` (test helper).
  - `pdfium_backend.rs`: real `PdfiumBackend` (dynamic library loading, metadata,
    outlines, page geometry/rotation, RGBA page rendering).
  - `engine.rs`: `PustakaEngine` implementing `DocumentEngine`.
  - `session.rs`: pure reader/navigation state (`ReaderSession`).
- Integration tests live in `engine/tests/` (PDFium tests skip gracefully if
  `libpdfium` is not installed).

## Rules

- No platform UI code.
- No OS dialogs/filesystem policy beyond abstract interfaces.
- Keep the contract usable from desktop now and FFI/WASM bindings later.
