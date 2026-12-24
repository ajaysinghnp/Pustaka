# Fixtures

Small, generated PDF fixtures used by tests and the built-in demo document.

- `demo.pdf` — 12-page A4 document with colored bands, page numbers, metadata
  title/author, and a 2-entry outline (`Cover` -> page 1, `Page 6` -> page 6).
  Embedded into the desktop app as the built-in demo.
- `rotated.pdf` — single landscape-displaying page (`/Rotate 90`) with a red
  corner marker, used to verify intrinsic page rotation handling.
- `rotated_text.pdf` — single `/Rotate 90` page with a short `Rotated Text`
  string, used to verify search highlight normalization on rotated pages.
- `links.pdf` — three pages with external URI and internal destination link
  annotations (the third page is `/Rotate 90`) plus a nested outline with an
  external bookmark link, used to verify page-link and TOC link extraction.

Do not commit large proprietary PDFs here.
