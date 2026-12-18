# Project Structure

This is the planned structure. Only create folders/files when the active phase needs them.

```text
Pustaka/
├── AGENTS.md
├── README.md
├── docs/
│   ├── REQUIREMENTS.md
│   ├── ARCHITECTURE.md
│   ├── DECISIONS.md
│   ├── ROADMAP.md
│   ├── PROJECT_STRUCTURE.md
│   └── agent/
│       └── WORKFLOW.md
├── core/
│   ├── README.md
│   ├── contracts/                 # API contract / data models
│   ├── engine/                    # Portable PDF + document core
│   └── tests/
├── platform/
│   ├── README.md
│   ├── desktop/                   # OS dialogs, paths, persistence adapters
│   ├── mobile/                    # Phase 2
│   └── web/                       # Phase 3
├── apps/
│   ├── README.md
│   ├── desktop/                   # Phase 1 installable desktop shell
│   ├── mobile/                    # Phase 2
│   └── web/                       # Phase 3
├── shared/
│   ├── fixtures/                  # Small test PDFs/assets
│   └── design/                    # Icons/tokens/mock references
└── .github/                       # CI/workflows when needed
```

## Ownership

| Path | Owns | Must not own |
|---|---|---|
| `core/contracts` | Stable API/types | UI/OS code |
| `core/engine` | PDF parsing/render/state logic | Native dialogs/windowing |
| `platform/*` | OS/browser integration | PDF business logic |
| `apps/*` | UI shell, input mapping, packaging | PDF parsing |
| `shared/fixtures` | Small test inputs | Large/proprietary PDFs |

## Phase 1 minimum to actually build

```text
core/
  contracts/
  engine/
apps/
  desktop/
platform/
  desktop/
shared/
  fixtures/
```

The `mobile/` and `web/` folders exist only as placeholders for structure/intent and should remain empty until their phase starts.
