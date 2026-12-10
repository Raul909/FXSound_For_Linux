#!/bin/bash
# Put your audio back to normal if FXSound could not do it itself.
#
# FXSound adds an "FXSound" output device while it runs, and an "FXSound
# Microphone" when the microphone is switched on, and removes them when it
# quits. If it is killed outright (or crashes), they can be left as the
# defaults with nothing behind them, so you hear nothing or send silence.
# Starting FXSound again also cleans this up; this script does it without it.
#
# Usage: ./scripts/reset-audio.sh [output-device-name]
#   With no argument, the first output device that is not FXSound's is used.

set -euo pipefail

if ! pactl info >/dev/null 2>&1; then
    echo "❌ No PulseAudio/PipeWire server answering (is pactl installed?)"
    exit 1
fi

TARGET="${1:-$(pactl list short sinks | awk '$2 != "fxsound_sink" && $2 != "fxsound_mic_sink" && $2 != "auto_null" {print $2; exit}')}"

# Unload FXSound's device, plus any loopback early development builds wired
# into it (scripts/setup-audio.sh in 1.1.x).
MODULES=$(pactl list short modules | awk '/sink_name=fxsound_sink/ || (/module-loopback/ && /fxsound_sink/) {print $1}')
if [ -z "$MODULES" ]; then
    echo "✓ No FXSound device present."
else
    for m in $MODULES; do
        pactl unload-module "$m" && echo "✓ Removed FXSound module #$m"
    done
fi

if [ -n "$TARGET" ]; then
    pactl set-default-sink "$TARGET"
    echo "✓ Default output: $TARGET"
else
    echo "⚠️  No other output device found; choose one in your sound settings."
fi

# The FXSound Microphone: its source first, then the sink feeding it.
MIC_MODULES=$(pactl list short modules | awk '/source_name=fxsound_mic( |$)/ {print $1}'; \
              pactl list short modules | awk '/sink_name=fxsound_mic_sink/ {print $1}')
if [ -n "$MIC_MODULES" ]; then
    for m in $MIC_MODULES; do
        pactl unload-module "$m" && echo "✓ Removed FXSound Microphone module #$m"
    done
    MIC="$(pactl list short sources | awk '$2 !~ /\.monitor$/ {print $2; exit}')"
    if [ -n "$MIC" ]; then
        pactl set-default-source "$MIC"
        echo "✓ Default microphone: $MIC"
    fi
fi
