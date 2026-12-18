# Platform Adapters

OS/runtime integration layers.

- `desktop/` — Windows/macOS/Linux adapters (file dialogs, app data paths, native integration).
- `mobile/` — Android/iOS adapters (Phase 2).
- `web/` — browser adapters (Phase 3).

Adapters implement small interfaces consumed by app shells; they must not contain PDF parsing/rendering logic.
