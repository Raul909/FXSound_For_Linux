#!/bin/bash
# The window in a tiling Wayland compositor (#529).
#
# Hyprland, sway and i3 decide how big a window is; the app has to make good
# use of whatever it gets. This runs the real app in a headless sway, forces it
# into the tiles people end up with, and checks a screenshot of each one:
#   - the panel fills the window (it used to stay 480 px wide in the middle of
#     a full-screen tile), and
#   - the status bar is in view (a window kept larger than its tile by its own
#     minimum size has its bottom edge cut off).
#
# Usage (a container or CI, like the routing suite; needs sway, grim, jq,
# imagemagick, python3-numpy and a PipeWire or PulseAudio install):
#   APP_BIN=... [OUT=/tmp/tiles] tests/tiling.sh [pw|pa]
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE/audio-routing" || exit 1
source ./session.sh "${1:-pw}" >/dev/null || exit 1
APP_BIN="${APP_BIN:-$HERE/../src-tauri/target/debug/fxsound-linux}"
OUT="${OUT:-/tmp/tiles}"
mkdir -p "$OUT"

# One output per run, resized for each case; no borders, gaps or bar, so the
# tile is exactly the output.
cat >/tmp/sway.conf <<'CONF'
output * bg #ff00ff solid_color
default_border none
CONF
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_SESSION_TYPE=wayland
sway -c /tmp/sway.conf >/tmp/sway.log 2>&1 &
for _ in $(seq 1 50); do
    SWAYSOCK=$(find "$XDG_RUNTIME_DIR" -name 'sway-ipc.*.sock' 2>/dev/null | head -1)
    [ -n "$SWAYSOCK" ] && break; sleep 0.2
done
export SWAYSOCK
[ -n "$SWAYSOCK" ] || { echo "sway did not start:"; tail -5 /tmp/sway.log; exit 1; }
WAYLAND_DISPLAY=$(basename "$(find "$XDG_RUNTIME_DIR" -name 'wayland-*' ! -name '*.lock' | head -1)")
export WAYLAND_DISPLAY
unset DISPLAY

# A fresh configuration, not what an earlier run saved (bypassed, say).
XDG_CONFIG_HOME=$(mktemp -d) GDK_BACKEND=wayland "$APP_BIN" >/tmp/app.log 2>&1 & APP=$!
window() { swaymsg -t get_tree | jq -c '.. | objects | select(.app_id? != null and .pid? == '"$APP"')'; }
for _ in $(seq 1 100); do [ -n "$(window)" ] && break; sleep 0.2; done
[ -n "$(window)" ] || { echo "the window did not open:"; tail -20 /tmp/app.log; exit 1; }
echo "app_id: $(window | jq -r .app_id)"

FAILED=0
# check <width> <height> <least share of the page the panel covers, in %>
check() {
    local size="${1}x$2" result
    swaymsg "output HEADLESS-1 mode --custom $size" >/dev/null
    sleep 2 # the window is resized, then the page lays itself out and paints
    rm -f "$OUT/$size.png" # never judge an earlier run's
    if ! grim "$OUT/$size.png"; then
        echo "  FAIL $size: no screenshot"; FAILED=1; return
    fi
    if result=$(convert "$OUT/$size.png" -depth 8 rgb:- | python3 "$HERE/tiling_check.py" "$1" "$2" "$3" 2>&1); then
        echo "  ok   $size: $result"
    else
        echo "  FAIL $size: ${result//$'\n'/; }"; FAILED=1
    fi
}
# On a 1920x1080 screen, with Hyprland's default gaps:
check 1890 1020 90   # a single window (the screenshot in #529)
check 940 1020 85    # half the screen
check 940 500 80     # a quarter
check 460 500 70     # an eighth
# Other screens:
check 2540 1380 90   # 2560x1440
check 1060 1860 85   # a portrait monitor
check 520 690 80     # the default size, as on other desktops

kill -0 "$APP" 2>/dev/null || { echo "  FAIL the app exited"; FAILED=1; }
kill -TERM "$APP" 2>/dev/null; wait "$APP" 2>/dev/null
swaymsg exit >/dev/null 2>&1
if [ "$FAILED" = 0 ]; then echo "All tiles filled."; else echo "Some tiles failed; screenshots in $OUT"; fi
exit "$FAILED"
