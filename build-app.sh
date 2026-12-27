#!/bin/bash
# Builds "Ronflex.app" and a zip.
# Usage: ./build-app.sh [--universal]   (Intel + Apple Silicon; needs both rustup targets)
set -euo pipefail
cd "$(dirname "$0")"
# No local paths in the distributed binary.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=."$'\x1f'"--remap-path-prefix=$HOME=/home"

VERSION=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
APP="dist/Ronflex.app"

echo "→ Compilation…"
if [ "${1:-}" = "--universal" ]; then
  cargo build --locked --release --target aarch64-apple-darwin
  cargo build --locked --release --target x86_64-apple-darwin
  BIN=target/universal-ronflex
  lipo -create target/{aarch64,x86_64}-apple-darwin/release/ronflex -output "$BIN"
else
  cargo build --locked --release
  BIN=target/release/ronflex
fi

echo "→ Paquet .app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Ronflex"

echo "→ Aperçu des PDF (PDFKit)"
scripts/build-pdfpages.sh "$APP/Contents/MacOS" "${1:-}" >/dev/null

ICONSET=$(mktemp -d)/Ronflex.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon-1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/icon-1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Ronflex.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Ronflex</string>
  <key>CFBundleDisplayName</key><string>Ronflex</string>
  <key>CFBundleIdentifier</key><string>local.ronflex</string>
  <key>CFBundleExecutable</key><string>Ronflex</string>
  <key>CFBundleIconFile</key><string>Ronflex</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.business</string>
  <key>NSAppleEventsUsageDescription</key><string>Ronflex prépare tes e-mails dans Mail avec le PDF en pièce jointe.</string>
</dict>
</plist>
PLIST

cp LICENSE.md NOTICE "$APP/Contents/Resources/"
python3 scripts/licences.py > "$APP/Contents/Resources/THIRD-PARTY-LICENCES.txt"
codesign --force --deep -s - "$APP"

echo "→ Zip"
rm -f dist/Ronflex.zip
ditto -c -k --keepParent "$APP" dist/Ronflex.zip
echo "OK : $APP et dist/Ronflex.zip (version $VERSION)"
