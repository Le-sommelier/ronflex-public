#!/bin/bash
# Compiles the PDF page renderer next to the given binary folder.
# Usage: scripts/build-pdfpages.sh <output-folder> [--universal]
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="${1:-target/debug}"
ARCHS="$(uname -m)"
[ "${2:-}" = "--universal" ] && ARCHS="arm64 x86_64"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
for a in $ARCHS; do
  swiftc -O -target "$a-apple-macos11" scripts/pdfpages.swift -o "$TMP/$a"
done
mkdir -p "$OUT"
lipo -create "$TMP"/* -output "$OUT/ronflex-pdfpages"
echo "$OUT/ronflex-pdfpages"
