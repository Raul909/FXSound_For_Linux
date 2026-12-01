#!/bin/bash
# Install a freshly built snap and check that, under strict confinement, it
# starts without the EGL abort, creates the FXSound device and routes audio.
#
# CI only: it installs snaps and enables a lingering systemd user session for
# the current user. snapd places every app process in a systemd scope and
# needs the user's own systemd instance for that — CI job steps run inside a
# system service, where `snap run` refuses to start ("... is not a snap cgroup
# for tag ..."). So the snap is launched as a transient unit of that user
# session, and PipeWire comes from the same session, as on a desktop.
#
# AUDIO=pa runs it on the system's PulseAudio instead (Ubuntu 22.04). Ubuntu's
# PulseAudio only lets classic snaps load modules, so there the snap cannot add
# its device: it must keep running, leave the audio alone and say why. If the
# policy is not in force, it must route correctly like under PipeWire.
#
# Usage: [AUDIO=pw|pa] tests/snap-smoke.sh path/to/fxsound-linux_*.snap
set -u
AUDIO="${AUDIO:-pw}"
[ -n "${CI:-}" ] || { echo "snap-smoke.sh installs snaps and changes the user session; CI only." >&2; exit 1; }
SNAP_FILE="$1"
HERE="$(cd "$(dirname "$0")" && pwd)"
SHOTS="${SHOTS:-$PWD/snap-smoke}"
mkdir -p "$SHOTS"
LOG="$SHOTS/snap-app.log"
: >"$LOG"
PASS=0; FAIL=0
expect() { local what="$1"; shift; if "$@"; then echo "  PASS: $what"; PASS=$((PASS + 1)); else echo "  FAIL: $what"; FAIL=$((FAIL + 1)); fi; }
wait_for() { local t=$1; shift; for _ in $(seq 1 $((t * 10))); do "$@" >/dev/null 2>&1 && return 0; sleep 0.1; done; return 1; }
# pipewire-pulse answers "Not supported" until WirePlumber's default metadata
# exists, so retry until the default has actually changed.
set_default() {
    for _ in $(seq 1 50); do
        pactl set-default-sink "$1" 2>/dev/null
        [ "$(pactl get-default-sink)" = "$1" ] && return 0
        sleep 0.2
    done
    echo "could not make $1 the default" >&2
    return 1
}

echo "=== installing"
sudo snap install --dangerous "$SNAP_FILE"
# Content snaps from the gnome extension: installed automatically from the
# store for published snaps, a local install needs them explicitly.
sudo snap install gnome-42-2204 gtk-common-themes >/dev/null 2>&1 || true
sudo snap connect fxsound-linux:gnome-42-2204 gnome-42-2204 2>/dev/null || true
sudo snap connect fxsound-linux:gtk-3-themes gtk-common-themes:gtk-3-themes 2>/dev/null || true
sudo snap connect fxsound-linux:icon-themes gtk-common-themes:icon-themes 2>/dev/null || true
snap connections fxsound-linux

echo "=== user session"
sudo loginctl enable-linger "$(id -un)"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
wait_for 30 test -S "$XDG_RUNTIME_DIR/bus" || { echo "no user session bus"; exit 1; }
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
if [ "$AUDIO" = pa ]; then
    systemctl --user start pulseaudio.socket pulseaudio.service
    SERVICES="pulseaudio"
else
    systemctl --user start pipewire.socket pipewire-pulse.socket wireplumber.service
    SERVICES="pipewire pipewire-pulse wireplumber"
fi
wait_for 30 pactl info || { echo "no audio server"; systemctl --user status $SERVICES --no-pager; exit 1; }
pactl info | grep -E "Server Name|Server Version"
[ "$AUDIO" = pa ] && { pactl list short modules | grep -q snap-policy && echo "  (snap policy module loaded)" || echo "  (no snap policy module)"; }

# Fake sound cards, as in audio-routing/session.sh: null sinks whose monitors
# record exactly what they would play.
for hw in hw_speakers:Speakers hw_headphones:Headphones; do
    if [ "$AUDIO" = pa ]; then
        pactl load-module module-null-sink sink_name="${hw%%:*}" sink_properties=device.description="${hw##*:}" >/dev/null
    else
        pw-cli create-node adapter "{ factory.name=support.null-audio-sink node.name=${hw%%:*} node.description=${hw##*:} media.class=Audio/Sink object.linger=true audio.position=[FL FR] }" >/dev/null
    fi
done
wait_for 10 sh -c 'pactl list short sinks | grep -q hw_headphones'
set_default hw_speakers
pactl list short sinks

Xvfb :99 -screen 0 1280x900x24 >/dev/null 2>&1 &
export DISPLAY=:99
python3 "$HERE/audio-routing/analyze.py" gen /tmp/probe.wav

running() { systemctl --user is-active --quiet fxsound-smoke; }
launch() {
    systemd-run --user --collect --unit=fxsound-smoke -E DISPLAY=:99 \
        -p StandardOutput="append:$LOG" -p StandardError="append:$LOG" \
        snap run fxsound-linux
}

# Phase 1, a fresh install: only the automatically connected plugs. Whether
# that may record depends on the audio server — PipeWire 1.0 (Ubuntu 24.04)
# has no snap audio policy and allows it; newer builds and Ubuntu's
# PulseAudio require audio-record. Either way FXSound must stay up, and
# either route correctly or leave the system's output alone.
echo "=== launching the snap without audio-record"
launch
sleep 25
expect "keeps running on a fresh install" running
if grep -q "Routing system audio through FXSound" "$LOG"; then
    echo "  (this audio server lets snaps record without audio-record)"
    expect "routes correctly on a fresh install" sh -c \
        '[ "$(pactl get-default-sink)" = fxsound_sink ] && pactl list sink-inputs | grep -q "FXSound Output"'
else
    expect "leaves the default output alone when it cannot route" \
        [ "$(pactl get-default-sink)" = hw_speakers ]
    [ "$AUDIO" = pa ] && expect "says that PulseAudio's snap policy is the reason" grep -q "snap policy" "$LOG"
fi
echo "  what it reported:"; grep -E "WARN|ERROR|Routing" "$LOG" | grep -v "Permission denied" | tail -5 | sed 's/^/    /'
import -window root "$SHOTS/snap-window-no-record.png" 2>/dev/null || true
systemctl --user stop fxsound-smoke
wait_for 10 sh -c '! systemctl --user is-active --quiet fxsound-smoke'
expect "no FXSound device left behind" sh -c '! pactl list short sinks | grep -q fxsound_sink'
set_default hw_speakers
: >"$LOG"

# Phase 2: exactly what the docs tell users to run.
sudo snap connect fxsound-linux:audio-record
snap connections fxsound-linux | grep -E "audio-|pulseaudio"
echo "=== launching the snap with audio-record connected"
launch
fx_output() {
    local idx
    idx=$(pactl list sink-inputs | awk '/^Sink Input #/{s=""} /^\tSink: /{s=$2} /media.name = "FXSound Output"/{print s; exit}')
    pactl list short sinks | awk -v i="$idx" '$1==i{print $2}'
}
if [ "$AUDIO" = pa ] && wait_for 60 grep -q "snap policy" "$LOG"; then
    # Ubuntu's snap policy is in force: nothing can make this work, so check
    # that the snap stays up, explains itself and leaves the audio alone.
    sleep 5
    expect "no EGL/Mesa abort" sh -c "! grep -qE 'libEGL fatal|DRI_Mesa|EGL_BAD|Aborting' '$LOG'"
    expect "still running" running
    expect "reports why it cannot route" grep -q "snap policy does not let snaps create audio devices" "$LOG"
    expect "the default output is untouched" [ "$(pactl get-default-sink)" = hw_speakers ]
    expect "no FXSound device was created" sh -c '! pactl list short sinks | grep -q fxsound_sink'
    import -window root "$SHOTS/snap-window.png" 2>/dev/null || true
    systemctl --user stop fxsound-smoke
    expect "exits cleanly when stopped" wait_for 10 sh -c '! systemctl --user is-active --quiet fxsound-smoke'
    echo "=== snap log"; grep -vE "dbind-WARNING" "$LOG" | tail -20
    echo "RESULT (snap, $AUDIO): $PASS passed, $FAIL failed"
    [ "$FAIL" -eq 0 ]; exit
fi
expect "routes system audio within 120 s" wait_for 120 grep -q "Routing system audio through FXSound" "$LOG"
sleep 3
expect "no EGL/Mesa abort" sh -c "! grep -qE 'libEGL fatal|DRI_Mesa|EGL_BAD|Aborting' '$LOG'"
expect "still running" running
expect "FXSound device is the system default" [ "$(pactl get-default-sink)" = fxsound_sink ]
expect "FXSound plays to the speakers" [ "$(fx_output)" = hw_speakers ]
# The tray icon's library comes from the gnome-42-2204 runtime (#518).
expect "the tray library loads under confinement" sh -c "! grep -qE 'no tray icon|Could not create the tray|tray icon panicked' '$LOG'"
import -window root "$SHOTS/snap-window.png" 2>/dev/null || true
OUT=$(cd "$HERE/audio-routing" && ./probe.sh hw_speakers --json | tail -1)
echo "  probe: $OUT"
expect "speakers receive exactly one copy, through FXSound" \
    [ "$(echo "$OUT" | python3 -c 'import json,sys; print(json.load(sys.stdin)["n_arrivals"])')" -eq 1 ]
systemctl --user stop fxsound-smoke
expect "exits cleanly when stopped" wait_for 10 sh -c '! systemctl --user is-active --quiet fxsound-smoke'
expect "default output restored" [ "$(pactl get-default-sink)" = hw_speakers ]
expect "FXSound device removed" sh -c '! pactl list short sinks | grep -q fxsound_sink'

echo "=== snap log"; grep -vE "dbind-WARNING" "$LOG" | tail -40
echo "RESULT (snap, $AUDIO): $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
