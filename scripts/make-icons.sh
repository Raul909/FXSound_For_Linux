#!/bin/bash
# Regenerate every icon from src-tauri/icons/icon.svg.
# Needs rsvg-convert (librsvg) and the frontend dependencies (for `tauri icon`).
set -euo pipefail
cd "$(dirname "$0")/.."
SVG=src-tauri/icons/icon.svg
TMP=$(mktemp -d); trap 'rm -rf -- "${TMP:?}"' EXIT

rsvg-convert -w 1024 -h 1024 "$SVG" -o "$TMP/icon-1024.png"
# Only what tauri.conf.json lists; the Windows Store, Android and iOS sets are
# not used.
bun run tauri icon "$TMP/icon-1024.png" -o "$TMP/out" >/dev/null 2>&1
for f in 32x32.png 64x64.png 128x128.png 128x128@2x.png icon.png icon.icns icon.ico; do
    [ -f "$TMP/out/$f" ] && cp "$TMP/out/$f" src-tauri/icons/
done

# Snap: menu entry icon (snap/gui) and the store/App Center icon.
rsvg-convert -w 512 -h 512 "$SVG" -o snap/gui/tonelynx.png
# Web: the app's own favicon and the landing page's.
cp "$SVG" public/favicon.svg
cp "$SVG" landing/favicon.svg
rsvg-convert -w 180 -h 180 "$SVG" -o landing/apple-touch-icon.png
echo "Icons regenerated from $SVG"
