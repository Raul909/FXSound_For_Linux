#!/bin/bash
# Put your audio back to normal if Tonelynx could not do it itself.
#
# Tonelynx adds a "Tonelynx" output device while it runs, and a "Tonelynx
# Microphone" when the microphone is switched on, and removes them when it
# quits. If it is killed outright (or crashes), they can be left as the
# defaults with nothing behind them, so you hear nothing or send silence.
# Starting Tonelynx again also cleans this up; this script does it without it.
# Devices of the old app (FXSound for Linux, up to 1.7.1) are removed too.
#
# Usage: ./scripts/reset-audio.sh [output-device-name]
#   With no argument, the first output device that is not Tonelynx's is used.

set -euo pipefail

if ! pactl info >/dev/null 2>&1; then
    echo "❌ No PulseAudio/PipeWire server answering (is pactl installed?)"
    exit 1
fi

TARGET="${1:-$(pactl list short sinks | awk '$2 !~ /^(tonelynx|fxsound)_(mic_)?sink$/ && $2 != "auto_null" {print $2; exit}')}"

# Unload Tonelynx's device, plus any loopback early development builds wired
# into it (scripts/setup-audio.sh in 1.1.x).
MODULES=$(pactl list short modules | awk '/sink_name=(tonelynx|fxsound)_sink/ || (/module-loopback/ && /(tonelynx|fxsound)_sink/) {print $1}')
if [ -z "$MODULES" ]; then
    echo "✓ No Tonelynx device present."
else
    for m in $MODULES; do
        pactl unload-module "$m" && echo "✓ Removed Tonelynx module #$m"
    done
fi

if [ -n "$TARGET" ]; then
    pactl set-default-sink "$TARGET"
    echo "✓ Default output: $TARGET"
else
    echo "⚠️  No other output device found; choose one in your sound settings."
fi

# The Tonelynx Microphone: its source first, then the sink feeding it.
MIC_MODULES=$(pactl list short modules | awk '/source_name=(tonelynx|fxsound)_mic( |$)/ {print $1}'; \
              pactl list short modules | awk '/sink_name=(tonelynx|fxsound)_mic_sink/ {print $1}')
if [ -n "$MIC_MODULES" ]; then
    for m in $MIC_MODULES; do
        pactl unload-module "$m" && echo "✓ Removed Tonelynx Microphone module #$m"
    done
    MIC="$(pactl list short sources | awk '$2 !~ /\.monitor$/ {print $2; exit}')"
    if [ -n "$MIC" ]; then
        pactl set-default-source "$MIC"
        echo "✓ Default microphone: $MIC"
    fi
fi
