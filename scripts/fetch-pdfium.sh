#!/usr/bin/env bash
# Download the platform PDFium shared library used by Pustaka into
# shared/vendor/pdfium/<platform>/. Run after cloning on a new machine.
set -euo pipefail

PDFIUM_RELEASE="8179"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

os="$(uname -s)"
arch="$(uname -m)"

case "$os/$arch" in
  Darwin/arm64) platform="macos-arm64"; archive="pdfium-mac-arm64.tgz" ;;
  Darwin/x86_64) platform="macos-x64"; archive="pdfium-mac-x64.tgz" ;;
  Linux/x86_64) platform="linux-x64"; archive="pdfium-linux-x64.tgz" ;;
  Linux/aarch64 | Linux/arm64) platform="linux-arm64"; archive="pdfium-linux-arm64.tgz" ;;
  *)
    echo "Unsupported platform: $os/$arch" >&2
    echo "Download a PDFium release manually from:" >&2
    echo "  https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F${PDFIUM_RELEASE}" >&2
    echo "then place libpdfium next to the Pustaka executable or set PDFIUM_LIB_PATH." >&2
    exit 1
    ;;
esac

dest="${ROOT}/shared/vendor/pdfium/${platform}"
lib="${dest}/lib/libpdfium.dylib"
if [[ "$platform" == linux-* ]]; then
  lib="${dest}/lib/libpdfium.so"
fi

if [[ -f "$lib" && -s "$lib" ]]; then
  echo "PDFium already present at $lib"
  exit 0
fi

mkdir -p "$dest"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

url="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F${PDFIUM_RELEASE}/${archive}"
echo "Downloading PDFium ${PDFIUM_RELEASE} (${platform})..."
curl -L --fail --retry 3 -o "${tmp}/${archive}" "$url"
tar -xzf "${tmp}/${archive}" -C "$dest"

echo "PDFium installed at $lib"
