#!/bin/bash
# Make an AppImage use the system's libwayland instead of a bundled copy.
#
# Why (#516): the AppImage is built on Ubuntu 22.04 and linuxdeploy bundles
# its libwayland 1.20. Mesa is never bundled, so on a current distro the
# host's libEGL (Mesa 26 on Arch, CachyOS, Manjaro...) gets loaded next to
# that old libwayland. Mesa links libwayland even on X11, and with the
# mismatched copy WebKit cannot create its EGL display: the web process
# aborts with "Could not create default EGL display: EGL_BAD_PARAMETER" and
# the window stays blank. Every desktop that runs GTK 3 has libwayland, and
# its ABI has been stable since 1.0, so the system copy is always the right
# one.
#
# Tauri runs linuxdeploy with fixed arguments, so instead of excluding the
# libraries up front this rewrites the finished AppImage: same runtime, same
# compression, same files minus libwayland-*.
#
# Usage: scripts/appimage-use-host-wayland.sh path/to/App.AppImage
# Needs: squashfs-tools, python3.
set -euo pipefail

APPIMAGE=$(realpath "$1")
WORK=$(mktemp -d)
trap 'rm -rf -- "${WORK:?}"' EXIT

# The squashfs image starts right after the runtime ELF, i.e. at the end of
# its section header table.
OFFSET=$(python3 - "$APPIMAGE" <<'EOF'
import struct, sys
head = open(sys.argv[1], "rb").read(64)
assert head[:4] == b"\x7fELF" and head[4] == 2, "not a 64-bit ELF AppImage"
shoff, = struct.unpack_from("<Q", head, 0x28)
shentsize, shnum = struct.unpack_from("<HH", head, 0x3A)
print(shoff + shentsize * shnum)
EOF
)
COMP=$(unsquashfs -s -o "$OFFSET" "$APPIMAGE" | awk '/^Compression /{print $2}')
[ -n "$COMP" ] || { echo "no squashfs image found in $APPIMAGE" >&2; exit 1; }

unsquashfs -q -n -d "$WORK/root" -o "$OFFSET" "$APPIMAGE"
REMOVED=$(find "$WORK/root/usr/lib" -maxdepth 1 -name 'libwayland-*.so*' -print -delete)
if [ -z "$REMOVED" ]; then
    echo "No bundled libwayland in $(basename "$APPIMAGE"); leaving it as it is."
    exit 0
fi
echo "Removed from $(basename "$APPIMAGE"):"
echo "$REMOVED" | sed "s|$WORK/root/|  |"

head -c "$OFFSET" "$APPIMAGE" >"$WORK/out.AppImage"
mksquashfs "$WORK/root" "$WORK/fs.squashfs" -root-owned -noappend -comp "$COMP" -quiet
cat "$WORK/fs.squashfs" >>"$WORK/out.AppImage"
chmod 755 "$WORK/out.AppImage"
mv "$WORK/out.AppImage" "$APPIMAGE"
echo "Rewrote $(basename "$APPIMAGE") ($COMP, $(du -h "$APPIMAGE" | cut -f1))."
