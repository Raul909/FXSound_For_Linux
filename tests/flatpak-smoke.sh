#!/bin/bash
# Install a freshly built Flatpak bundle and check that, in the sandbox, it
# starts, adds the FXSound device, routes the system's audio through it,
# keeps to one copy and leaves the audio as it found it when it exits (#534).
# Then that "Start at login" works through the Background portal, or without
# one, and that the FXSound repository updates and installs it.
#
# CI only: it installs Flatpak runtimes for the user and enables a lingering
# systemd user session. The audio server and D-Bus come from that session, as
# on a desktop, and `flatpak run` puts the app in a scope of it.
#
# AUDIO=pa runs it on PulseAudio instead of PipeWire. PORTAL=stub gives the
# desktop a Background portal (tests/portal-stub.py); without it, the
# portal is whatever the installed backends provide.
#
# The argument is CI's `flatpak` artifact: fxsound-linux.flatpak, and site/
# from flatpak/build-repo.sh built for http://127.0.0.1:8123.
#
# Usage: [AUDIO=pw|pa] [PORTAL=stub] tests/flatpak-smoke.sh path/to/flatpak-artifact
set -u
AUDIO="${AUDIO:-pw}"
PORTAL="${PORTAL:-}"
[ -n "${CI:-}" ] || { echo "flatpak-smoke.sh installs Flatpaks and changes the user session; CI only." >&2; exit 1; }
ARTIFACT="$(realpath "$1")"
BUNDLE="$ARTIFACT/fxsound-linux.flatpak"
SITE_URL=http://127.0.0.1:8123
APP=io.github.Raul909.FXSound_For_Linux
HERE="$(cd "$(dirname "$0")" && pwd)"
SHOTS="${SHOTS:-$PWD/flatpak-smoke}"
mkdir -p "$SHOTS"
LOG="$SHOTS/flatpak-app.log"
: >"$LOG"
PASS=0; FAIL=0
expect() { local what="$1"; shift; if "$@"; then echo "  PASS: $what"; PASS=$((PASS + 1)); else echo "  FAIL: $what"; FAIL=$((FAIL + 1)); fi; }
wait_for() { local t=$1; shift; for _ in $(seq 1 $((t * 10))); do "$@" >/dev/null 2>&1 && return 0; sleep 0.1; done; return 1; }
default_sink() { pactl info | sed -n 's/^Default Sink: //p'; }
# pipewire-pulse answers "Not supported" until WirePlumber's default metadata
# exists, so retry until the default has actually changed.
set_default() {
    for _ in $(seq 1 50); do
        pactl set-default-sink "$1" 2>/dev/null
        [ "$(default_sink)" = "$1" ] && return 0
        sleep 0.2
    done
    echo "could not make $1 the default" >&2
    return 1
}

# The FXSound repository, served as GitHub Pages serves it.
python3 -m http.server 8123 --bind 127.0.0.1 --directory "$ARTIFACT/site" >"$SHOTS/http.log" 2>&1 &
wait_for 10 curl -sf "$SITE_URL/repo/config" || { echo "the repository is not being served"; exit 1; }

echo "=== installing"
flatpak --version
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
# The bundle names its runtime's repository; installing it brings the GNOME
# runtime from Flathub, as on a user's machine.
flatpak install --user -y --noninteractive "$BUNDLE" || { echo "could not install the bundle"; exit 1; }
flatpak info --user "$APP"
EXPORTS="$HOME/.local/share/flatpak/exports/share"
expect "the menu entry is exported" test -f "$EXPORTS/applications/$APP.desktop"
expect "the menu entry starts the Flatpak" grep -q "^Exec=.*flatpak run .*$APP" "$EXPORTS/applications/$APP.desktop"
expect "the icon is exported" test -f "$EXPORTS/icons/hicolor/128x128/apps/$APP.png"
grep -E "^(Name|Exec|Icon|StartupWMClass)=" "$EXPORTS/applications/$APP.desktop" | sed 's/^/    /'
ORIGIN="$(flatpak info --user --show-origin "$APP")"
flatpak remotes --user --columns=name,url | sed 's/^/    /'
remote_url() { flatpak remotes --user --columns=name,url | awk -v r="$1" '$1==r{print $2}'; }
expect "the bundle adds the FXSound repository for updates" [ "$(remote_url "$ORIGIN")" = "$SITE_URL/repo/" ]
# Flatpak keeps a remote's keys in <name>.trustedkeys.gpg and checks every
# summary and commit against them when gpg-verify is on.
remote_option() { sed -n "/^\[remote \"$ORIGIN\"\]/,/^\[/p" "$HOME/.local/share/flatpak/repo/config" | grep -qx "$1"; }
expect "with its signing key, so updates are checked" test -s "$HOME/.local/share/flatpak/repo/$ORIGIN.trustedkeys.gpg"
expect "and signatures are required" remote_option gpg-verify=true

echo "=== user session"
sudo loginctl enable-linger "$(id -un)"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
wait_for 30 test -S "$XDG_RUNTIME_DIR/bus" || { echo "no user session bus"; exit 1; }
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
if [ "$PORTAL" = stub ]; then
    # xdg-desktop-portal reads the backends when it starts, which is later,
    # on the first portal call.
    printf '[portal]\nDBusName=org.freedesktop.impl.portal.desktop.fxsoundtest\nInterfaces=org.freedesktop.impl.portal.Background;\n' \
        | sudo install -Dm644 /dev/stdin /usr/share/xdg-desktop-portal/portals/fxsoundtest.portal
    mkdir -p "$HOME/.config/xdg-desktop-portal"
    printf '[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.Background=fxsoundtest\n' \
        >"$HOME/.config/xdg-desktop-portal/portals.conf"
    python3 "$HERE/portal-stub.py" >"$SHOTS/portal-stub.log" 2>&1 &
    wait_for 10 grep -q serving "$SHOTS/portal-stub.log" || { cat "$SHOTS/portal-stub.log"; exit 1; }
fi
if [ "$AUDIO" = pa ]; then
    # PulseAudio quits 20 s after its last client leaves, and the fake sound
    # cards below would go with it; keep it up, as audio-routing/session.sh does.
    mkdir -p "$HOME/.config/pulse"
    echo "exit-idle-time = -1" >"$HOME/.config/pulse/daemon.conf"
    systemctl --user start pulseaudio.socket pulseaudio.service
    SERVICES="pulseaudio"
else
    systemctl --user start pipewire.socket pipewire-pulse.socket wireplumber.service
    SERVICES="pipewire pipewire-pulse wireplumber"
fi
wait_for 30 pactl info || { echo "no audio server"; systemctl --user status $SERVICES --no-pager; exit 1; }
pactl info | grep -E "Server Name|Server Version"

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
# Desktop portals (settings, file chooser) start from the user session, as on
# a desktop, and need to know the display.
systemctl --user import-environment DISPLAY
python3 "$HERE/audio-routing/analyze.py" gen /tmp/probe.wav

# The app's process, seen from outside the sandbox.
app_pid() { pgrep -u "$(id -u)" -x fxsound-linux | head -1; }
running() { [ -n "$(app_pid)" ]; }
# SIGTERM, as at logout: FXSound must put the audio back as it found it.
stop_app() {
    local pid
    pid="$(app_pid)"
    [ -n "$pid" ] && kill -TERM "$pid"
    wait_for 15 sh -c '! pgrep -u "$(id -u)" -x fxsound-linux'
}
fx_output() {
    local idx
    idx=$(pactl list sink-inputs | awk '/^Sink Input #/{s=""} /^\tSink: /{s=$2} /media.name = "FXSound Output"/{print s; exit}')
    pactl list short sinks | awk -v i="$idx" '$1==i{print $2}'
}
SHARED="$XDG_RUNTIME_DIR/app/$APP"

echo "=== launching it from the menu entry's command"
flatpak run "$APP" >>"$LOG" 2>&1 &
expect "routes system audio within 120 s" wait_for 120 grep -q "Routing system audio through FXSound" "$LOG"
sleep 3
expect "no EGL/Mesa abort" sh -c "! grep -qE 'libEGL fatal|DRI_Mesa|EGL_BAD|Aborting' '$LOG'"
expect "still running" running
expect "FXSound device is the system default" [ "$(default_sink)" = fxsound_sink ]
expect "FXSound plays to the speakers" [ "$(fx_output)" = hw_speakers ]
expect "the tray library loads in the sandbox" sh -c "! grep -qE 'no tray icon|Could not create the tray|tray icon panicked' '$LOG'"
expect "the tray icon's image is where the desktop's panel can read it" sh -c "ls '$SHARED'/tray-icon/*.png"
expect "the single-instance socket is where every run of the app finds it" test -S "$SHARED/fxsound-linux-$(id -u).sock"
# A window whose page never loaded is one flat colour; the interface has many.
import -window root "$SHOTS/flatpak-window.png" 2>/dev/null || true
COLOURS=$(convert "$SHOTS/flatpak-window.png" -format %k info: 2>/dev/null || echo 0)
echo "  ($COLOURS colours on screen)"
expect "the window shows the interface" [ "$COLOURS" -gt 30 ]
if [ "$COLOURS" -le 30 ]; then
    echo "  diagnostics:"
    pgrep -a -u "$(id -u)" -f "WebKit|fxsound|portal" | sed 's/^/    /'
    flatpak list --user --columns=application,branch | sed 's/^/    /'
    flatpak run --command=sh "$APP" -c 'ls /usr/lib/x86_64-linux-gnu/GL 2>&1; env | grep -E "^(WEBKIT|LIBGL|GDK|GTK)"' 2>&1 | sed 's/^/    /'
fi
OUT=$(cd "$HERE/audio-routing" && ./probe.sh hw_speakers --json | tail -1)
echo "  probe: $OUT"
expect "speakers receive exactly one copy, through FXSound" \
    [ "$(echo "$OUT" | python3 -c 'import json,sys; print(json.load(sys.stdin)["n_arrivals"])')" -eq 1 ]

echo "=== switching on \"Start at login\" in Settings"
AUTOSTART="$HOME/.config/autostart"
PORTAL_ENTRY="$AUTOSTART/$APP.desktop"
OWN_ENTRY="$AUTOSTART/fxsound-linux.desktop"
entry() { for f in "$PORTAL_ENTRY" "$OWN_ENTRY"; do [ -f "$f" ] && echo "$f"; done | head -1; }
WIN=$(xdotool search --name "FXSound for Linux" | head -1)
eval "$(xdotool getwindowgeometry --shell "$WIN")"
press() { xdotool windowfocus --sync "$WIN" key --clearmodifiers "$@" 2>/dev/null; sleep 0.5; }
# The tabs sit 45.5% of the way down, Settings at 84.6% across (as in
# audio-routing/screenshots.sh). From the Settings tab, Tab reaches the
# language, the visualizer, running in the background, then this switch.
xdotool mousemove $((X + WIDTH * 846 / 1000)) $((Y + HEIGHT * 455 / 1000)) click 1
sleep 2
# The entry appears just before the desktop answers, and the switch ignores
# presses until FXSound has the answer; let it settle before the next one.
settle() { sleep 2; }
press Tab Tab Tab Tab space
wait_for 20 sh -c "[ -n \"\$(ls '$PORTAL_ENTRY' '$OWN_ENTRY' 2>/dev/null)\" ]"
settle
ENTRY="$(entry)"
import -window root "$SHOTS/flatpak-settings.png" 2>/dev/null || true
if [ "$PORTAL" = stub ]; then
    expect "the Background portal adds FXSound to the startup apps" [ "$ENTRY" = "$PORTAL_ENTRY" ]
    expect "and FXSound writes no entry of its own" test ! -e "$OWN_ENTRY"
    expect "the app logs the desktop's answer" grep -q "The desktop will start FXSound at login" "$LOG"
else
    echo "  (entry: ${ENTRY:-none})"
    expect "an entry is added to the startup apps, by the portal or by FXSound" [ -n "$ENTRY" ]
fi
EXEC="$(sed -n 's/^Exec=//p' "$ENTRY" 2>/dev/null | head -1)"
echo "  Exec=$EXEC"
expect "the entry starts this Flatpak in the background" \
    sh -c "case '$EXEC' in *'flatpak run'*'$APP'*'--background'*) true ;; *) false ;; esac"
press space
expect "switching it off removes the entry" \
    wait_for 20 sh -c "[ -z \"\$(ls '$PORTAL_ENTRY' '$OWN_ENTRY' 2>/dev/null)\" ]"
settle
press space
expect "switching it on again adds it back" wait_for 20 test -f "$ENTRY"
settle
expect "with no error shown" sh -c "! grep -q 'did not change its startup apps' '$LOG'"

echo "=== launching it a second time"
timeout 60 flatpak run "$APP" >"$SHOTS/second-launch.log" 2>&1
SECOND=$?
sed 's/^/    /' "$SHOTS/second-launch.log" | tail -5
expect "a second launch hands over to the running one and exits" \
    sh -c "[ $SECOND -eq 0 ] && grep -q 'already running' '$SHOTS/second-launch.log'"
expect "the first one is still running" running
expect "there is still one FXSound device" [ "$(pactl list short sinks | grep -c fxsound_sink)" -eq 1 ]

expect "exits cleanly when stopped" stop_app
expect "default output restored" [ "$(default_sink)" = hw_speakers ]
expect "FXSound device removed" sh -c '! pactl list short sinks | grep -q fxsound_sink'
echo "=== log of the first run"; grep -vE "dbind-WARNING" "$LOG" | tail -40
: >"$LOG"

# The command "Start at login" put in the desktop's autostart folder.
echo "=== starting it the way the autostart entry does"
sh -c "$EXEC" >>"$LOG" 2>&1 &
expect "routes system audio when started at login" wait_for 120 grep -q "Routing system audio through FXSound" "$LOG"
expect "FXSound device is the system default" [ "$(default_sink)" = fxsound_sink ]
expect "exits cleanly when stopped" stop_app
expect "default output restored" [ "$(default_sink)" = hw_speakers ]
expect "FXSound device removed" sh -c '! pactl list short sinks | grep -q fxsound_sink'

echo "=== log of the autostart run"; grep -vE "dbind-WARNING" "$LOG" | tail -15

# CI's repository holds a newer commit than the bundle (see ci.yml).
echo "=== updating from the FXSound repository"
BEFORE="$(flatpak info --user --show-commit "$APP")"
NEWEST="$(flatpak remote-info --user --show-commit "$ORIGIN" "$APP" 2>&1)"
echo "  installed $BEFORE, repository $NEWEST"
flatpak update --user -y --noninteractive "$APP" 2>&1 | tail -5 | sed 's/^/    /'
AFTER="$(flatpak info --user --show-commit "$APP")"
expect "flatpak update installs the repository's newest commit" \
    sh -c "[ '$AFTER' = '$NEWEST' ] && [ '$AFTER' != '$BEFORE' ]"

echo "=== installing from the .flatpakref"
flatpak uninstall --user -y --noninteractive "$APP" >/dev/null
# Uninstalling the bundle's app also removes the remote it added.
flatpak remote-delete --user --force "$ORIGIN" 2>/dev/null || true
flatpak install --user -y --noninteractive --from "$SITE_URL/fxsound-linux.flatpakref" 2>&1 | tail -5 | sed 's/^/    /'
expect "the one-line install works and names the repository fxsound-linux" \
    [ "$(flatpak info --user --show-origin "$APP" 2>/dev/null)" = fxsound-linux ]
expect "and installs the newest commit" [ "$(flatpak info --user --show-commit "$APP" 2>/dev/null)" = "$NEWEST" ]
echo "RESULT (flatpak, $AUDIO): $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
