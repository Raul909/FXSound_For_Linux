#!/bin/bash
# Run the AppImage on current Arch Linux: it must render its window (#516: the
# bundled WebKit aborted with EGL_BAD_PARAMETER next to a newer Mesa) and pass
# the whole audio-routing suite on Arch's PipeWire.
#
# Runs inside an archlinux container, as root; see the appimage-arch job in
# .github/workflows/ci.yml. Usage: tests/appimage-arch.sh path/to/App.AppImage
set -u
APPIMAGE=$(realpath "$1")
HERE="$(cd "$(dirname "$0")" && pwd)"

# pacman's download sandbox needs syscalls some container runtimes (and CPU
# emulation) block. pacman 7.1 splits the switch in two; older ones have one.
if grep -q 'DisableSandboxSyscalls' /etc/pacman.conf; then
    sed -i 's/^#\s*DisableSandboxSyscalls/DisableSandboxSyscalls/' /etc/pacman.conf
else
    sed -i '0,/^\[options\]/s//[options]\nDisableSandbox/' /etc/pacman.conf
fi
pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xwininfo xdotool imagemagick mesa \
    pipewire pipewire-pulse wireplumber libpulse dbus sox python-numpy procps-ng psmisc \
    ttf-dejavu squashfs-tools >/tmp/pacman.log 2>&1 || { tail -20 /tmp/pacman.log; exit 1; }
pacman -Q mesa wayland pipewire wireplumber webkit2gtk-4.1 2>/dev/null | sed 's/^/  /'

id tester >/dev/null 2>&1 || useradd -m tester
cd /home/tester
# The AppImage can unpack itself; under CPU emulation it cannot run at all, so
# fall back to reading the squashfs image that follows the runtime directly.
"$APPIMAGE" --appimage-extract >/dev/null 2>&1 || unsquashfs -q -n -d squashfs-root -o "$(python3 -c '
import struct, sys
h = open(sys.argv[1], "rb").read(64)
o, = struct.unpack_from("<Q", h, 0x28); e, n = struct.unpack_from("<HH", h, 0x3A)
print(o + e * n)' "$APPIMAGE")" "$APPIMAGE"
chown -R tester: squashfs-root
if ls squashfs-root/usr/lib/libwayland-* >/dev/null 2>&1; then
    echo "FAIL: the AppImage still bundles libwayland (see scripts/appimage-use-host-wayland.sh)"
    exit 1
fi
cp -r "$HERE" /home/tester/tests && chown -R tester: /home/tester/tests
# The microphone tests speak a real recording (tests/audio-routing/mic_analyze.py).
install -D -m 644 "$HERE/../src-tauri/tests/fixtures/speech-48k.wav" \
    /home/tester/src-tauri/tests/fixtures/speech-48k.wav

echo "=== window renders"
su tester -c '
    Xvfb :98 -screen 0 1280x900x24 >/dev/null 2>&1 & X=$!
    sleep 1
    DISPLAY=:98 XDG_RUNTIME_DIR=/tmp/rt-render ./squashfs-root/AppRun >/tmp/render.log 2>&1 & A=$!
    sleep 20
    pgrep -u tester -f WebKitWebProcess >/dev/null && echo "  PASS: the web process is running" || echo "  FAIL: no web process"
    grep -q EGL_BAD_PARAMETER /tmp/render.log && echo "  FAIL: EGL_BAD_PARAMETER abort" || echo "  PASS: no EGL abort"
    kill $A $X 2>/dev/null; wait $A 2>/dev/null
' | tee /tmp/render-result
grep -q FAIL /tmp/render-result && { grep -iE "egl|abort|error" /tmp/render.log | head; exit 1; }

echo "=== routing suite on Arch"
su tester -c "cd /home/tester/tests/audio-routing && APP_BIN=/home/tester/squashfs-root/AppRun ./verify.sh pw"
