#!/bin/bash
# Capture the README / store screenshots from the real app: a real PipeWire
# session, real audio playing through FXSound, the window rendered by
# WebKitGTK at 2x. Nothing is mocked up.
#
# Usage (in the routing test container, see README.md):
#   OUT=/src/shots APP_BIN=... tests/audio-routing/screenshots.sh
# Install fonts-inter first for the intended typeface.
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
source ./session.sh pw >/dev/null || exit 1
OUT="${OUT:-/tmp/shots}"; mkdir -p "$OUT"
APP_BIN="${APP_BIN:-$HERE/../../src-tauri/target/debug/fxsound-linux}"

# The device most laptops show under PipeWire.
add_hw hw_builtin "Built-in Audio Analog Stereo"
for _ in $(seq 1 50); do
    pactl set-default-sink hw_builtin 2>/dev/null
    [ "$(pactl get-default-sink)" = hw_builtin ] && break; sleep 0.2
done

# Start on the Music preset, playing to that device.
mkdir -p "$HOME/.config/com.fxsound.linux"
cat >"$HOME/.config/com.fxsound.linux/settings.json" <<'EOF'
{
  "powered": true,
  "preset": "Music",
  "eq": [3, 2, 1, 0, -1, 0, 2, 3, 3, 2],
  "effects": { "fidelity": 65, "ambiance": 40, "dynamic": 50, "surround": 30, "bass": 45 },
  "output_device": "hw_builtin"
}
EOF

# A bigger screen for the 2x window.
pkill -x Xvfb; sleep 0.3
Xvfb :99 -screen 0 1600x1600x24 >/tmp/xvfb.log 2>&1 &
sleep 0.5

GDK_SCALE=2 "$APP_BIN" >/tmp/app.log 2>&1 & APP=$!
for _ in $(seq 1 100); do grep -q "Routing system audio" /tmp/app.log && break; sleep 0.1; done

# Brown plus pink noise at a modest level: energy falls off with frequency
# roughly as it does in music, so the bars show a natural slope with the
# preset's curve on top, without hitting full scale.
sox -n -r 48000 -c 2 /tmp/brown.wav synth 40 brownnoise vol 0.10 2>/dev/null
sox -n -r 48000 -c 2 /tmp/pink.wav synth 40 pinknoise vol 0.025 2>/dev/null
sox -m /tmp/brown.wav /tmp/pink.wav /tmp/music.wav tremolo 1.2 30 2>/dev/null
paplay /tmp/music.wav & PLAY=$!
sleep 6

WIN=$(xdotool search --name "FXSound for Linux" | head -1)
import -window "$WIN" "$OUT/raw-eq.png"
eval "$(xdotool getwindowgeometry --shell "$WIN")"
# The Effects tab sits at 73% of the width, 45.5% of the way down.
xdotool mousemove $((X + WIDTH * 73 / 100)) $((Y + HEIGHT * 455 / 1000)) click 1
sleep 3
import -window "$WIN" "$OUT/raw-effects.png"

kill "$PLAY" 2>/dev/null
kill -TERM "$APP"; wait "$APP" 2>/dev/null
echo "Saved $OUT/raw-eq.png and $OUT/raw-effects.png (${WIDTH}x${HEIGHT})"
