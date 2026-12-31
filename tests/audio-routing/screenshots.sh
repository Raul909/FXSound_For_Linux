#!/bin/bash
# Capture the README / store screenshots from the real app: a real PipeWire
# session, real audio playing through Tonelynx, the window rendered by
# WebKitGTK at 2x. Nothing is mocked up.
#
# Usage (in the routing test container, see README.md):
#   OUT=/src/shots APP_BIN=... tests/audio-routing/screenshots.sh
# Install fonts-inter first for the intended typeface.
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
source ./session.sh pw >/dev/null || exit 1
OUT="${OUT:-/tmp/shots}"; mkdir -p "$OUT"
APP_BIN="${APP_BIN:-$HERE/../../src-tauri/target/debug/tonelynx}"

# The device most laptops show under PipeWire.
add_hw hw_builtin "Built-in Audio Analog Stereo"
# And its microphone: a null sink whose monitor is remapped into a source,
# playing a person reading aloud (src-tauri/tests/fixtures, public domain).
pactl load-module module-null-sink sink_name=mic_feed "sink_properties='device.description=\"mic feed\"'" \
    rate=48000 channels=1 channel_map=mono >/dev/null
pactl load-module module-remap-source master=mic_feed.monitor source_name=mic_builtin \
    "source_properties='device.description=\"Built-in Audio Analog Stereo\"'" channels=1 channel_map=mono >/dev/null
pactl set-default-source mic_builtin
for _ in $(seq 1 50); do
    pactl set-default-sink hw_builtin 2>/dev/null
    [ "$(pactl get-default-sink)" = hw_builtin ] && break; sleep 0.2
done

# Start on the Music preset, playing to that device.
mkdir -p "$HOME/.config/io.github.raul909.tonelynx"
cat >"$HOME/.config/io.github.raul909.tonelynx/settings.json" <<'EOF'
{
  "powered": true,
  "preset": "Music",
  "eq": [3, 2, 1, 0, -1, 0, 2, 3, 3, 2],
  "effects": { "fidelity": 65, "ambiance": 40, "dynamic": 50, "surround": 30, "bass": 45 },
  "output_device": "hw_builtin",
  "mic": { "enabled": true, "mode": "isolation", "auto_gain": true }
}
EOF

# A bigger screen for the 2x window.
pkill -x Xvfb; sleep 0.3
Xvfb :99 -screen 0 1600x1600x24 >/tmp/xvfb.log 2>&1 &
sleep 0.5

# A panel that shows tray icons, as on Ubuntu, KDE and most desktops, so the
# Settings tab reads as it does there (needs python3-gi). Without one it
# explains how to get the window back without a tray instead.
python3 -c '
from gi.repository import Gio, GLib
Gio.bus_own_name(Gio.BusType.SESSION, "org.kde.StatusNotifierWatcher", 0, None, None, None)
GLib.MainLoop().run()' 2>/dev/null & WATCHER=$!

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

# Only the visible one: GTK keeps hidden windows named after the program.
WIN=$(xdotool search --onlyvisible --name '^Tonelynx$' | head -1)
import -window "$WIN" "$OUT/raw-eq.png"
eval "$(xdotool getwindowgeometry --shell "$WIN")"
# The tabs sit 45.5% of the way down; four across the 480 px panel in a 520 px
# window: Effects, Microphone and Settings at 38.5%, 61.5% and 84.6%.
tab() { xdotool mousemove $((X + WIDTH * $1 / 1000)) $((Y + HEIGHT * 455 / 1000)) click 1; sleep 3; }
tab 385
import -window "$WIN" "$OUT/raw-effects.png"
# Someone talking into the microphone, so its meters show a voice.
( for _ in 1 2 3 4 5; do paplay --device=mic_feed "$HERE/../../src-tauri/tests/fixtures/speech-48k.wav"; done ) & TALK=$!
tab 615
sleep 2
import -window "$WIN" "$OUT/raw-mic.png"
# The same in the light theme, then back: the switch is at 461,40 of 520x690.
# The pointer goes back to the tab, or the switch's tooltip would be in it.
theme_switch() { xdotool mousemove $((X + WIDTH * 461 / 520)) $((Y + HEIGHT * 40 / 690)) click 1; tab 615; }
theme_switch
import -window "$WIN" "$OUT/raw-mic-light.png"
theme_switch
kill "$TALK" 2>/dev/null
tab 846
import -window "$WIN" "$OUT/raw-settings.png"

kill "$PLAY" 2>/dev/null
kill -TERM "$APP"; wait "$APP" 2>/dev/null
kill "$WATCHER" 2>/dev/null
echo "Saved raw-eq.png, raw-effects.png, raw-mic.png, raw-mic-light.png and raw-settings.png in $OUT (${WIDTH}x${HEIGHT})"
