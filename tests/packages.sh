#!/bin/bash
# Check what a desktop finds in each package: the app's entry in the menu, its
# icon, and the description that software centres show.
#
# Up to 1.7.0 the menu said "tonelynx", in no category, and no package
# included the description.
#
# Usage: tests/packages.sh [bundle folder]
# Needs: dpkg, bsdtar (libarchive-tools).
set -euo pipefail

REPO=$(realpath "$(dirname "$0")/..")
BUNDLES=$(realpath "${1:-$REPO/src-tauri/target/release/bundle}")
WORK=$(mktemp -d)
trap 'rm -rf -- "${WORK:?}"' EXIT

fail() {
    echo "❌ $1" >&2
    exit 1
}

# check <package> <folder it was unpacked to>
check() {
    local package="$1" share="$2/usr/share"
    local entry="$share/applications/tonelynx.desktop"
    local description="$share/metainfo/io.github.raul909.tonelynx.metainfo.xml"

    cmp "$REPO/packaging/tonelynx.desktop" "$entry" ||
        fail "$package: the menu entry is not the one in packaging/"
    cmp "$REPO/packaging/io.github.raul909.tonelynx.metainfo.xml" "$description" ||
        fail "$package: the description is not the one in packaging/"

    # The names inside the two files must match what is installed.
    local icon launches
    icon=$(sed -n 's/^Icon=//p' "$entry")
    [ -f "$share/icons/hicolor/128x128/apps/$icon.png" ] ||
        fail "$package: the menu entry's icon, $icon, is not installed"
    launches=$(sed -n 's/.*<launchable type="desktop-id">\(.*\)<.*/\1/p' "$description")
    [ -f "$share/applications/$launches" ] ||
        fail "$package: the description belongs to $launches, which is not installed"

    echo "✅ $package"
}

dpkg-deb -x "$BUNDLES"/deb/*.deb "$WORK/deb"
check .deb "$WORK/deb"
# The .rpm's name comes from the same setting (productName in tauri.conf.json).
NAME=$(dpkg-deb -f "$BUNDLES"/deb/*.deb Package)
grep -q "<pkgname>$NAME</pkgname>" "$REPO/packaging/io.github.raul909.tonelynx.metainfo.xml" ||
    fail "the description does not name the package, $NAME"

mkdir "$WORK/rpm"
bsdtar -xf "$BUNDLES"/rpm/*.rpm -C "$WORK/rpm"
check .rpm "$WORK/rpm"

(cd "$WORK" && "$BUNDLES"/appimage/*.AppImage --appimage-extract >/dev/null)
check AppImage "$WORK/squashfs-root"
