#!/bin/bash
# End-to-end checks of Tonelynx's audio routing against a real audio server:
# no doubling, no feedback, volume and mute, the power button, device changes,
# unplugging, a second launch, clean exit, music already playing, crash
# recovery, server restarts, a frozen server, running in the background, and
# the microphone: noise suppression on real speech, following the system's
# microphone, and giving it back on quit or after a crash.
#
# Usage: verify.sh pw|pa     (APP_BIN overrides the binary under test)
# See README.md; run it in a container or CI, never on your desktop session.
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
MODE="${1:-pw}"
source ./session.sh "$MODE" || exit 1
python3 analyze.py gen /tmp/probe.wav
APP_BIN="${APP_BIN:-$HERE/../../src-tauri/target/debug/tonelynx}"
[ -x "$APP_BIN" ] || { echo "No app binary at $APP_BIN (see README.md)" >&2; exit 1; }
: > /tmp/app.log
PASS=0; FAIL=0
pass() { echo "  PASS: $*"; PASS=$((PASS + 1)); }
fail() { echo "  FAIL: $*"; FAIL=$((FAIL + 1)); }
expect() { local what="$1"; shift; if "$@"; then pass "$what"; else fail "$what"; fi; }

start_app() { "$APP_BIN" >>/tmp/app.log 2>&1 & APP=$!; }
wait_for() { # <seconds> <command...>: poll until the command succeeds
    local t=$1; shift
    for _ in $(seq 1 $((t * 10))); do "$@" && return 0; sleep 0.1; done; return 1
}
# The app's window. GTK also keeps hidden ones, named after the program.
window() { xdotool search --onlyvisible --name '^Tonelynx$' 2>/dev/null | head -1; }
window_open() { [ -n "$(window)" ]; }
log_count() { grep -c "$1" /tmp/app.log; }
routing_count() { log_count "Routing system audio through Tonelynx"; }
default_is() { [ "$(pactl get-default-sink)" = "$1" ]; }
sink_count() { pactl list short sinks | awk '{print $2}' | grep -cx "$1"; }
no_sink() { [ "$(sink_count "$1")" -eq 0 ]; }
fx_output() {
    local idx
    idx=$(pactl list sink-inputs | awk '/^Sink Input #/{s=""} /^\tSink: /{s=$2} /media.name = "Tonelynx Output"/{print s; exit}')
    pactl list short sinks | awk -v i="$idx" '$1==i{print $2}'
}
fx_capture() {
    local idx
    idx=$(pactl list source-outputs | awk '/^Source Output #/{s=""} /^\tSource: /{s=$2} /media.name = "Tonelynx Capture"/{print s; exit}')
    pactl list short sources | awk -v i="$idx" '$1==i{print $2}'
}
output_is() { [ "$(fx_output)" = "$1" ]; }
probe_json() { ./probe.sh "$1" --json | tail -1; }
arrivals() { probe_json "$1" | python3 -c "import json,sys; print(json.load(sys.stdin)['n_arrivals'])"; }
probe_report() { # <sink>: prints arrivals/gain/tail and returns them in globals
    local j; j=$(probe_json "$1")
    N=$(echo "$j" | python3 -c "import json,sys; print(json.load(sys.stdin)['n_arrivals'])")
    GAIN=$(echo "$j" | python3 -c "import json,sys; a=json.load(sys.stdin)['arrivals']; print(a[0]['gain_db'] if a else 'none')")
    TAIL=$(echo "$j" | python3 -c "import json,sys; print(json.load(sys.stdin)['tail_rms_db'])")
    echo "    $1: $N arrival(s), first at ${GAIN} dB, level after the sound ends ${TAIL} dBFS"
}
# Sample where the UI (main) thread sleeps, without pausing the process the
# way attaching gdb would. A healthy GTK main loop idles in poll; the 1.1.4
# hang sat in a futex inside pa_threaded_mainloop_wait.
main_thread_free() {
    local w seen=""
    for _ in $(seq 1 20); do
        w=$(cat "/proc/$APP/task/$APP/wchan" 2>/dev/null)
        seen="$seen $w"
        case "$w" in *poll*) echo "    main thread sleeps in: $w"; return 0 ;; esac
        sleep 0.05
    done
    echo "    main thread never seen polling:$seen"
    return 1
}
# Tonelynx's playback queue (ms), as the server reports it.
queue_ms() {
    pactl list sink-inputs | python3 -c "
import sys,re
for b in sys.stdin.read().split('Sink Input #'):
    if 'Tonelynx Output' in b:
        print(int(re.search(r'Buffer Latency: (\d+)',b).group(1))//1000); break
else: print(99999)"
}
# PulseAudio null sinks (our fake hardware) wake up with a large first block
# that leaves a temporary backlog, and parecord starts late on them; let the
# output settle before probing, as a listener would.
settle_output() {
    [ "$MODE" = "pa" ] || return 0
    wait_for 12 bash -c '[ "$(queue_ms)" -le 100 ]' || echo "    (queue still $(queue_ms) ms)"
    sleep 0.5
}
export -f queue_ms
module_of() { pactl list short modules | awk -v n="sink_name=$1" 'index($0, n){print $1; exit}'; }

echo; echo "=== 1. Launch"
start_app
# 20 s: the first launch also loads the large debug binary from a cold disk,
# which took over 10 s on a CI runner. Relaunches below route within a second.
expect "Tonelynx routes system audio within 20 s" wait_for 20 sh -c '[ "$(grep -c "Routing system audio through Tonelynx" /tmp/app.log)" -ge 1 ]'
sleep 1
expect "UI main thread is free (not blocked on the audio server)" main_thread_free
expect "Tonelynx device is the system default" default_is tonelynx_sink
expect "no Tonelynx Microphone until it is switched on" [ "$(pactl list short sources | awk '{print $2}' | grep -cx tonelynx_mic)" -eq 0 ]
expect "exactly one Tonelynx device exists" [ "$(sink_count tonelynx_sink)" -eq 1 ]
expect "Tonelynx records its own device's monitor" [ "$(fx_capture)" = "tonelynx_sink.monitor" ]
expect "Tonelynx plays to the speakers" output_is hw_speakers
./graph.sh

echo; echo "=== 2. No doubling, no feedback"
probe_report hw_speakers
expect "speakers receive exactly one copy of the sound" [ "$N" -eq 1 ]
expect "nothing keeps sounding after it ends (no feedback)" python3 -c "import sys; sys.exit(0 if $TAIL < -60 else 1)"
expect "headphones stay silent" [ "$(arrivals hw_headphones)" -eq 0 ]

echo; echo "=== 2b. Volume keys and mute"
# Tonelynx is the default device now, so the desktop's volume slider, the
# volume keys and mute all act on it. They must still reach the speakers.
probe_report hw_speakers; FULL=$GAIN
pactl set-sink-volume tonelynx_sink 30%
probe_report hw_speakers
expect "lowering the Tonelynx volume lowers the speakers (by >10 dB)" \
    python3 -c "import sys; sys.exit(0 if '$GAIN' != 'none' and $FULL - $GAIN > 10 else 1)"
pactl set-sink-volume tonelynx_sink 100%
pactl set-sink-mute tonelynx_sink 1
expect "muting the Tonelynx device silences the speakers" [ "$(arrivals hw_speakers)" -eq 0 ]
pactl set-sink-mute tonelynx_sink 0
probe_report hw_speakers
expect "unmuting restores the sound" [ "$N" -eq 1 ]

echo; echo "=== 2c. Power button (pressed in the UI) bypasses processing"
# The power button is the first control in the window: focus the window and
# press it from the keyboard, as a user could.
WIN=$(window)
press() { xdotool windowfocus --sync "$WIN" key --clearmodifiers "$@" 2>/dev/null; sleep 0.5; }
# On PulseAudio's null sinks parecord sometimes starts late and catches only
# part of the burst, which reads several dB low. A real fault repeats; that
# does not, so allow a few probes.
probe_until() { # <python condition on N and GAIN>
    for _ in 1 2 3; do
        settle_output
        probe_report hw_speakers
        [ "$GAIN" != none ] && python3 -c "import sys; N=$N; GAIN=$GAIN; sys.exit(0 if $1 else 1)" && return 0
    done
    return 1
}
probe_report hw_speakers; ON=$GAIN
press Tab space          # Tab reaches the power button first; focus stays there
expect "power off plays the sound unprocessed (gain within 1 dB of 0)" \
    probe_until "N == 1 and abs(GAIN) < 1"
press space
expect "power on processes it again" probe_until "N == 1 and abs(GAIN - $ON) < 1"

echo; echo "=== 3. User picks Headphones in the system sound settings"
pactl set-default-sink hw_headphones
expect "Tonelynx follows to the headphones" wait_for 5 output_is hw_headphones
expect "Tonelynx puts itself back as the default" wait_for 5 default_is tonelynx_sink
settle_output
probe_report hw_headphones
expect "headphones receive exactly one copy" [ "$N" -eq 1 ]
expect "speakers are now silent" [ "$(arrivals hw_speakers)" -eq 0 ]

echo; echo "=== 4. Headphones unplugged, then plugged back in"
remove_hw hw_headphones
expect "Tonelynx falls back to the speakers" wait_for 5 output_is hw_speakers
settle_output
probe_report hw_speakers
expect "speakers receive exactly one copy" [ "$N" -eq 1 ]
add_hw hw_headphones Headphones
expect "Tonelynx returns to the chosen headphones when they come back" wait_for 5 output_is hw_headphones
expect "Tonelynx is still the default" default_is tonelynx_sink

echo; echo "=== 5. Launching a second copy"
"$APP_BIN" >/tmp/app2.log 2>&1 &
SECOND=$!
expect "second copy exits within 5 s" wait_for 5 sh -c "! kill -0 $SECOND 2>/dev/null"
expect "second copy reports the running one" grep -q "already running" /tmp/app2.log
expect "still exactly one Tonelynx device" [ "$(sink_count tonelynx_sink)" -eq 1 ]
expect "first copy still routes audio" output_is hw_headphones

echo; echo "=== 6. Clean exit (SIGTERM)"
kill -TERM "$APP"
expect "Tonelynx exits within 5 s" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "Tonelynx device removed" no_sink tonelynx_sink
expect "default restored to the device Tonelynx was playing to" default_is hw_headphones
if [ "$MODE" = "pw" ]; then
    probe_report hw_headphones
    expect "audio plays directly again, unprocessed" python3 -c "import sys; sys.exit(0 if $N == 1 and abs($GAIN) < 0.5 else 1)"
else
    # PulseAudio's null sink does not capture a direct paplay faithfully even
    # when Tonelynx never ran (harness limitation), so check the routing itself.
    paplay --latency-msec=20 /tmp/probe.wav & P=$!; sleep 0.5
    SINK_IDX=$(pactl list sink-inputs | awk '/^Sink Input #/{s=""} /^\tSink: /{s=$2} /application.name = "paplay"/{print s; exit}')
    wait $P
    expect "apps play directly to the restored device again" [ "$(pactl list short sinks | awk -v i="$SINK_IDX" '$1==i{print $2}')" = "hw_headphones" ]
fi
SETTINGS="$HOME/.config/io.github.raul909.tonelynx/settings.json"
expect "settings were saved" test -f "$SETTINGS"
expect "chosen output device remembered" grep -q '"output_device": "hw_headphones"' "$SETTINGS"

echo; echo "=== 6b. Music already playing when Tonelynx starts, and when it quits"
# Long, quiet pink noise standing in for a music player that was started first.
sox -n -r 48000 -c 2 /tmp/music.wav synth 60 pinknoise vol 0.05 2>/dev/null
paplay /tmp/music.wav & MUSIC=$!
music_on() { # the paplay stream is playing into sink $1
    local idx
    # By the player's process: another paplay (a voice into a fake
    # microphone) may be playing at the same time.
    idx=$(pactl list sink-inputs | awk -v pid="\"$MUSIC\"" '/^Sink Input #/{s=""} /^\tSink: /{s=$2} $1 == "application.process.id" && $3 == pid {print s; exit}')
    kill -0 "$MUSIC" 2>/dev/null && [ "$(pactl list short sinks | awk -v i="$idx" '$1==i{print $2}')" = "$1" ]
}
expect "(the music starts on the headphones)" wait_for 5 music_on hw_headphones
BEFORE=$(routing_count)
start_app
wait_for 10 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
expect "the playing music moves into Tonelynx" wait_for 5 music_on tonelynx_sink
expect "Tonelynx plays it on the device it was playing on" output_is hw_headphones
kill -TERM "$APP"
expect "Tonelynx exits within 5 s" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
if wait_for 3 music_on hw_headphones; then
    pass "the music moves back to the headphones and keeps playing"
else
    fail "the music moves back to the headphones and keeps playing"
    IDX=$(pactl list sink-inputs | awk '/^Sink Input #/{s=""} /^\tSink: /{s=$2} /application.name = "paplay"/{print s; exit}')
    echo "    (the music is on sink '$IDX' $(pactl list short sinks | awk -v i="$IDX" '$1==i{print $2}'); player $(kill -0 "$MUSIC" 2>/dev/null && echo running || echo gone); default output $(pactl get-default-sink))"
fi
kill "$MUSIC" 2>/dev/null; wait "$MUSIC" 2>/dev/null

echo; echo "=== 6c. Stopped while it is still starting (its window isn't up yet)"
UNCLEAN=0
for _ in 1 2 3 4 5; do
    start_app
    for _ in $(seq 1 500); do [ "$(sink_count tonelynx_sink)" -gt 0 ] && break; sleep 0.02; done
    kill -TERM "$APP"
    wait_for 6 sh -c "! kill -0 $APP 2>/dev/null" || UNCLEAN=$((UNCLEAN + 1))
    [ "$(sink_count tonelynx_sink)" -eq 0 ] || UNCLEAN=$((UNCLEAN + 1))
done
expect "it always cleans up (5 tries)" [ "$UNCLEAN" -eq 0 ]

echo; echo "=== 7. Crash, then relaunch"
pactl set-default-sink hw_speakers
BEFORE=$(routing_count)
start_app
wait_for 10 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
kill -KILL "$APP"; sleep 1
expect "(after SIGKILL the leftover device is still there, as expected)" [ "$(sink_count tonelynx_sink)" -eq 1 ]
# The same from FXSound for Linux, this app's old name (legacy.rs).
pactl load-module module-null-sink sink_name=fxsound_sink >/dev/null
BEFORE=$(routing_count)
start_app
expect "relaunch cleans up and routes again within 10 s" wait_for 10 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
sleep 1
expect "exactly one Tonelynx device after recovery" [ "$(sink_count tonelynx_sink)" -eq 1 ]
expect "the old app's leftover device is removed too" no_sink fxsound_sink
OUT=$(fx_output)
probe_report "$OUT"
expect "audio flows again ($OUT), exactly one copy" [ "$N" -eq 1 ]

echo; echo "=== 8. Audio server restarts underneath Tonelynx"
# Sections 8 and 9 break the server on purpose; errors logged there are
# expected. Everywhere else the app must log none (checked at the end).
LOG_BREAK_FROM=$(wc -l < /tmp/app.log)
BEFORE=$(routing_count)
if [ "$MODE" = "pw" ]; then
    pkill -x pipewire-pulse; sleep 0.5; pipewire-pulse >>/tmp/pipewire-pulse.log 2>&1 &
else
    pulseaudio -k 2>/dev/null; sleep 0.5
    pulseaudio --daemonize=no --exit-idle-time=-1 --log-target=file:/tmp/pulseaudio.log >/dev/null 2>&1 &
    wait_for 5 pactl info >/dev/null
    # A restarted PulseAudio re-detects its sound cards; recreate ours.
    add_hw hw_speakers Speakers
    add_hw hw_headphones Headphones
fi
expect "Tonelynx reconnects within 20 s" wait_for 20 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
sleep 1
expect "exactly one Tonelynx device after reconnect" [ "$(sink_count tonelynx_sink)" -eq 1 ]
OUT=$(fx_output)
probe_report "${OUT:-hw_speakers}"
expect "audio flows after reconnect, exactly one copy" [ "$N" -eq 1 ]

echo; echo "=== 9. Audio server hangs (stopped) while Tonelynx starts"
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
SERVER=$( [ "$MODE" = "pw" ] && pgrep -x pipewire-pulse || pgrep -x pulseaudio )
kill -STOP $SERVER
BEFORE=$(routing_count)
start_app
sleep 7
expect "app is alive while the server is frozen" kill -0 "$APP"
expect "UI main thread stays free while the server is frozen" main_thread_free
expect "a timeout is reported instead of hanging" grep -q "timed out waiting for" /tmp/app.log
kill -CONT $SERVER
expect "recovers once the server responds (within 25 s)" wait_for 25 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "clean exit leaves no Tonelynx device" no_sink tonelynx_sink

echo; echo "=== 10. Power use and running in the background (#518)"
LOG_BREAK_TO=$(wc -l < /tmp/app.log)
no_window() { [ -z "$(window)" ]; }
no_web_process() { ! pgrep -x WebKitWebProces >/dev/null; }
routed_again() { wait_for 20 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $1 ]"; }
# Tonelynx plays to the device chosen earlier in this suite; it is
# remembered, so every check below follows it.
BEFORE=$(routing_count)
start_app
expect "Tonelynx routes system audio" routed_again "$BEFORE"
OUT=$(fx_output)
echo "    playing to: $OUT"
wait_for 10 window_open
# Nothing is playing: once the bars have settled the visualizer must stop
# drawing. 1.2.1 woke the web process ~240 times a second here, forever.
sleep 4
read -r WAKEUPS WEB_MS WEB_PROCS < <(python3 webload.py 4)
echo "    web view in silence: $WAKEUPS wake-ups/s, $WEB_MS ms/s CPU, $WEB_PROCS process(es)"
expect "there is a web process to measure" [ "${WEB_PROCS:-0}" -gt 0 ]
expect "the web view idles in silence (under 120 wake-ups/s; 1.2.1: ~240)" [ "${WAKEUPS:-999}" -lt 120 ]
# From the page's margin (--bg-deepest in src/index.css, under a faint shadow).
page_is() { # dark|light
    local win red
    win=$(window)
    [ -n "$win" ] || return 1 # without a window, `import` waits for a click
    red=$(import -window "$win" -crop 1x1+3+3 +repage -depth 8 rgb:- 2>/dev/null | od -An -tu1 -N1 | tr -d ' ')
    case "$1" in
        dark) [ "${red:-255}" -lt 10 ] ;;
        light) [ "${red:-0}" -gt 200 ] ;;
    esac
}
expect "the window is dark unless light is chosen" page_is dark
eval "$(xdotool getwindowgeometry --shell "$(window)")"
xdotool mousemove $((X + 461)) $((Y + 40)) click 1 # the theme switch, in the default 520x690 window
expect "the theme switch makes the window light" wait_for 5 page_is light
expect "and the choice is saved" wait_for 5 grep -q '"theme": "light"' "$SETTINGS"
python3 xclose.py "$(window)"
expect "with no tray icon, closing the window still quits" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "and restores the system's output" default_is "$OUT"

# "Keep running when closed" switched on in the Settings tab.
python3 - "$SETTINGS" <<'EOF'
import json, sys
s = json.load(open(sys.argv[1]))
s["run_in_background"] = True
json.dump(s, open(sys.argv[1], "w"))
EOF
BEFORE=$(routing_count)
start_app
expect "Tonelynx routes system audio" routed_again "$BEFORE"
wait_for 10 window_open
expect "the window opens in the theme chosen last time" wait_for 5 page_is light
sleep 1
python3 xclose.py "$(window)"
expect "the window closes" wait_for 5 no_window
expect "its web process exits, taking the drawing work with it" wait_for 5 no_web_process
expect "Tonelynx keeps running" kill -0 "$APP"
expect "Tonelynx is still the default output" default_is tonelynx_sink
probe_report "$OUT"
expect "sound is still processed: exactly one copy" [ "$N" -eq 1 ]
"$APP_BIN" >/tmp/app2.log 2>&1
expect "opening Tonelynx again brings the window back" wait_for 10 window_open
expect "in the same, single copy" [ "$(sink_count tonelynx_sink)" -eq 1 ]
kill -TERM "$APP"
expect "quits on SIGTERM" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "and restores the system's output" default_is "$OUT"

# Started at login: the autostart entry runs `tonelynx --background`.
BEFORE=$(routing_count)
"$APP_BIN" --background >>/tmp/app.log 2>&1 & APP=$!
expect "--background routes system audio" routed_again "$BEFORE"
sleep 2
expect "--background opens no window" no_window
expect "--background starts no web process" no_web_process
probe_report "$OUT"
expect "and processes the sound: exactly one copy" [ "$N" -eq 1 ]
"$APP_BIN" --background >/tmp/app2.log 2>&1
sleep 1
expect "a second --background launch leaves the window closed" no_window
kill -TERM "$APP"
expect "quits on SIGTERM" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "clean exit leaves no Tonelynx device" no_sink tonelynx_sink


echo; echo "=== 11. Microphone: the Tonelynx Microphone, with noise suppression"
# Fake microphones that play a recording: a null sink, and its monitor
# remapped into a real source (Tonelynx's own microphone is built the same
# way, so this also proves module-remap-source works on this server).
# Quoted as Tonelynx quotes its own (mic.rs): PulseAudio's argument parser
# ends an unquoted value at the first space, so a description with spaces
# must reach it as 'device.description="…"'.
add_mic() { # <name> <description>
    pactl load-module module-null-sink sink_name="${1}_feed" "sink_properties='device.description=\"$2 feed\"'" \
        rate=48000 channels=1 channel_map=mono >/dev/null
    pactl load-module module-remap-source master="${1}_feed.monitor" source_name="$1" \
        "source_properties='device.description=\"$2\"'" channels=1 channel_map=mono >/dev/null
    for _ in $(seq 1 30); do pactl list short sources | awk '{print $2}' | grep -qx "$1" && return 0; sleep 0.1; done
}
remove_mic() { # <name>: unplug a fake microphone
    local m
    for m in $(pactl list short modules | awk -v a="source_name=$1 " -v b="sink_name=${1}_feed " \
        'index($0 " ", a) || index($0 " ", b) {print $1}'); do
        pactl unload-module "$m"
    done
}
source_count() { pactl list short sources | awk '{print $2}' | grep -cx "$1"; }
no_source() { [ "$(source_count "$1")" -eq 0 ]; }
app_cpu() { # <pid> <seconds>: the whole process's CPU time, in ms per second
    python3 - "$@" <<'EOF'
import os, sys, time
pid, secs = sys.argv[1], float(sys.argv[2])
def ticks():
    f = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
    return int(f[11]) + int(f[12])
a = ticks(); time.sleep(secs); b = ticks()
print(round((b - a) * 1000 / os.sysconf("SC_CLK_TCK") / secs, 1))
EOF
}
below() { python3 -c "import sys; v=sys.argv[1]; sys.exit(0 if v not in ('', 'None') and float(v) < float(sys.argv[2]) else 1)" "$1" "$2"; }
thread_cpu() { # <pid> <thread name> <seconds>: its CPU time, in ms per second
    python3 - "$@" <<'EOF'
import os, sys, time
pid, name, secs = sys.argv[1], sys.argv[2], float(sys.argv[3])
task = f"/proc/{pid}/task"
tid = next(t for t in os.listdir(task) if open(f"{task}/{t}/comm").read().strip() == name)
def ticks():
    f = open(f"{task}/{tid}/stat").read().rsplit(")", 1)[1].split()
    return int(f[11]) + int(f[12])  # utime + stime
a = ticks(); time.sleep(secs); b = ticks()
print(round((b - a) * 1000 / os.sysconf("SC_CLK_TCK") / secs, 1))
EOF
}
default_source_is() { [ "$(pactl get-default-source)" = "$1" ]; }
mic_records() { # the source Tonelynx's microphone capture records
    local idx
    idx=$(pactl list source-outputs | awk '/^Source Output #/{s=""} /^\tSource: /{s=$2} /media.name = "Tonelynx Microphone capture"/{print s; exit}')
    pactl list short sources | awk -v i="$idx" '$1==i{print $2}'
}
mic_records_is() { [ "$(mic_records)" = "$1" ]; }
mic_running() { grep -c "Processing the microphone" /tmp/app.log; }
mic_started_after() { [ "$(mic_running)" -gt "$1" ]; }
set_mic() { # <enabled> <mode> <auto_gain> [input]
    python3 -c '
import json, sys
path, enabled, mode, agc = sys.argv[1:5]
s = json.load(open(path))
mic = s.get("mic", {})
mic.update({"enabled": enabled == "true", "mode": mode, "auto_gain": agc == "true"})
if len(sys.argv) > 5:
    mic["input"] = sys.argv[5]
s["mic"] = mic
json.dump(s, open(path, "w"))
' "$SETTINGS" "$@"
}
# Speak into the fake microphone and record what the Tonelynx Microphone
# delivers; prints the measurement as JSON.
talk() {
    # The real microphone and the Tonelynx Microphone, recorded together: the
    # offset between them is Tonelynx's delay.
    local mic; mic=$(mic_records)
    parecord --device="$mic" --channels=1 --rate=48000 --format=s16le --file-format=wav --latency-msec=10 /tmp/mic_raw.wav & local RAW=$!
    parecord --device=tonelynx_mic --channels=1 --rate=48000 --format=s16le --file-format=wav --latency-msec=10 /tmp/mic_out.wav & local REC=$!
    # PulseAudio's null sinks hand a new recording its first block late
    # (about 1.6 s, see settle_output); let both recordings get going first.
    if [ "$MODE" = pa ]; then sleep 2.5; else sleep 0.5; fi
    paplay --device="${mic}_feed" /tmp/mic_in.wav
    sleep 0.8
    kill -INT "$REC" "$RAW" 2>/dev/null; wait "$REC" "$RAW" 2>/dev/null
    python3 mic_analyze.py measure /tmp/mic_in.wav /tmp/mic_out.wav /tmp/mic_raw.wav
}
field() { python3 -c "import json,sys; print(json.loads(sys.argv[1]).get(sys.argv[2], 'None'))" "$2" "$1"; }
at_least() { python3 -c "import sys; v=sys.argv[1]; sys.exit(0 if v != 'None' and float(v) >= float(sys.argv[2]) else 1)" "$1" "$2"; }
within() { python3 -c "import sys; v=sys.argv[1]; sys.exit(0 if v != 'None' and abs(float(v)) <= float(sys.argv[2]) else 1)" "$1" "$2"; }
between() { python3 -c "import sys; v=sys.argv[1]; sys.exit(0 if v != 'None' and float(sys.argv[2]) <= float(v) <= float(sys.argv[3]) else 1)" "$1" "$2" "$3"; }

add_mic mic_builtin "Built-in Microphone"
add_mic mic_usb "USB Headset Microphone"
pactl set-default-source mic_builtin
python3 mic_analyze.py gen /tmp/mic_in.wav

set_mic true standard false
BEFORE=$(mic_running)
start_app
expect "the Tonelynx Microphone starts within 15 s" wait_for 15 mic_started_after "$BEFORE"
sleep 1
expect "exactly one Tonelynx Microphone exists" [ "$(source_count tonelynx_mic)" -eq 1 ]
expect "it is the default microphone" default_source_is tonelynx_mic
expect "Tonelynx records the real microphone" mic_records_is mic_builtin
expect "the sound you hear is still routed through Tonelynx" default_is tonelynx_sink
OUT=$(fx_output)
probe_report "$OUT"
expect "and processed: exactly one copy on $OUT" [ "$N" -eq 1 ]

M=$(talk); echo "    standard: $M"
expect "Standard: noise in the pauses at least 15 dB quieter" at_least "$(field pause_reduction_db "$M")" 15
expect "Standard: the voice keeps its level (within 4 dB)" within "$(field voice_change_db "$M")" 4
expect "Tonelynx adds under 100 ms of delay" between "$(field delay_ms "$M")" 0 100

# What the microphone costs. The noise removal itself is under 1% of a core
# (voice.rs cost_of_processing); the rest is waking up every 10 ms to keep
# the voice's delay low, about 3.5% of a core in all in a release build.
# Debug builds (the routing CI jobs) run Tonelynx's own code unoptimized, so
# they get more room; either limit still catches a busy loop.
case "$APP_BIN" in */debug/*) CPU_LIMIT=150 ;; *) CPU_LIMIT=60 ;; esac
paplay --device="$(mic_records)_feed" /tmp/mic_in.wav & SPEAK=$!
sleep 1
MIC_CPU=$(thread_cpu "$APP" tonelynx-mic 4)
kill "$SPEAK" 2>/dev/null; wait "$SPEAK" 2>/dev/null
echo "    microphone thread while processing a voice: $MIC_CPU ms of CPU per second"
expect "the microphone costs under $((CPU_LIMIT / 10))% of a core" below "$MIC_CPU" "$CPU_LIMIT"
paplay /tmp/music.wav & MUSIC=$!
paplay --device="$(mic_records)_feed" /tmp/mic_in.wav & SPEAK=$!
sleep 1
BOTH_CPU=$(app_cpu "$APP" 4)
expect "music and the microphone together: the music plays through Tonelynx" music_on tonelynx_sink
expect "and keeps playing" kill -0 "$MUSIC"
kill "$SPEAK" "$MUSIC" 2>/dev/null; wait "$SPEAK" "$MUSIC" 2>/dev/null
echo "    Tonelynx with music playing and the microphone on: $BOTH_CPU ms of CPU per second"

# The system settings pick another microphone: Tonelynx follows it and stays
# the default.
pactl set-default-source mic_usb
expect "Tonelynx follows to the newly chosen microphone" wait_for 5 mic_records_is mic_usb
expect "and puts itself back as the default microphone" wait_for 5 default_source_is tonelynx_mic

kill -TERM "$APP"
expect "Tonelynx exits within 5 s" wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "the Tonelynx Microphone is removed" [ "$(source_count tonelynx_mic)" -eq 0 ]
expect "and its internal feed too" no_sink tonelynx_mic_sink
expect "the default microphone is the real one in use again" default_source_is mic_usb
expect "the microphone choice was remembered" grep -q '"input": "mic_usb"' "$SETTINGS"

# Voice isolation: the gate silences the pauses entirely.
set_mic true isolation false mic_builtin
pactl set-default-source mic_builtin
BEFORE=$(mic_running)
start_app
wait_for 15 mic_started_after "$BEFORE"
sleep 1
expect "the chosen microphone is used" mic_records_is mic_builtin
M=$(talk); echo "    voice isolation: $M"
expect "Voice isolation: pauses at least 35 dB quieter" at_least "$(field pause_reduction_db "$M")" 35
expect "Voice isolation: the voice keeps its level (within 4 dB)" within "$(field voice_change_db "$M")" 4

# A crash leaves the microphone behind; the next launch cleans it up.
kill -KILL "$APP"; sleep 1
expect "(after SIGKILL the Tonelynx Microphone is still there, as expected)" [ "$(source_count tonelynx_mic)" -eq 1 ]
BEFORE=$(mic_running)
start_app
expect "the relaunch sets the microphone up again" wait_for 15 mic_started_after "$BEFORE"
sleep 1
expect "exactly one Tonelynx Microphone after recovery" [ "$(source_count tonelynx_mic)" -eq 1 ]
expect "and one internal feed" [ "$(sink_count tonelynx_mic_sink)" -eq 1 ]
M=$(talk); echo "    after recovery: $M"
expect "the voice still comes through after recovery" within "$(field voice_change_db "$M")" 4

# Every microphone unplugged: Tonelynx says so, keeps the Tonelynx Microphone
# (silent) so calls keep their input, and waits without busy-polling the
# server (it looked twice per 10 ms poll before 1.5.0 shipped).
NOMIC=$(log_count "No microphone left to record")
remove_mic mic_builtin
remove_mic mic_usb
expect "with no microphone left, Tonelynx reports it" wait_for 5 sh -c "[ \$(grep -c 'No microphone left to record' /tmp/app.log) -gt $NOMIC ]"
expect "the Tonelynx Microphone stays, so calls keep their input" [ "$(source_count tonelynx_mic)" -eq 1 ]
sleep 1
CPU=$(thread_cpu "$APP" tonelynx-mic 4)
echo "    microphone thread with no microphone: $CPU ms of CPU per second"
expect "and it waits quietly (under 20 ms of CPU a second)" python3 -c "import sys; sys.exit(0 if float(sys.argv[1]) < 20 else 1)" "${CPU:-999}"
add_mic mic_builtin "Built-in Microphone"
expect "a microphone plugged back in is processed at once" wait_for 5 mic_records_is mic_builtin
M=$(talk); echo "    plugged back in: $M"
expect "the voice comes through again" within "$(field voice_change_db "$M")" 4
add_mic mic_usb "USB Headset Microphone"

# Chosen only in Tonelynx: that microphone is recorded, but quitting gives
# back the system's own default from before, not Tonelynx's choice.
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
set_mic true standard false mic_usb
pactl set-default-source mic_builtin
BEFORE=$(mic_running)
start_app
expect "the microphone starts" wait_for 15 mic_started_after "$BEFORE"
sleep 1
expect "the microphone chosen in Tonelynx is recorded" mic_records_is mic_usb
expect "while the system's default is the Tonelynx Microphone" default_source_is tonelynx_mic
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
expect "quitting gives back the default from before Tonelynx" default_source_is mic_builtin

# A crash, then the microphone switched off before the next launch: the
# leftover Tonelynx Microphone is removed anyway.
set_mic true standard false mic_builtin
BEFORE=$(mic_running)
start_app
wait_for 15 mic_started_after "$BEFORE"
sleep 1
kill -KILL "$APP"; sleep 1
expect "(after SIGKILL the Tonelynx Microphone is still there, as expected)" [ "$(source_count tonelynx_mic)" -eq 1 ]
# The same from the old app (legacy.rs).
pactl load-module module-null-sink sink_name=fxsound_mic_sink >/dev/null
pactl load-module module-remap-source master=fxsound_mic_sink.monitor source_name=fxsound_mic >/dev/null
set_mic false standard true
BEFORE=$(mic_running)
start_app
expect "switched off, a crash's leftover Tonelynx Microphone is removed" wait_for 10 no_source tonelynx_mic
expect "and its internal feed" wait_for 5 no_sink tonelynx_mic_sink
expect "the old app's leftover microphone is removed too" wait_for 5 no_source fxsound_mic
expect "and its internal feed" wait_for 5 no_sink fxsound_mic_sink
sleep 1
expect "and nothing is recorded" [ "$(mic_running)" -eq "$BEFORE" ]

# Switched off: Tonelynx starts without touching the microphone at all.
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"
set_mic false standard true
pactl set-default-source mic_builtin
BEFORE=$(routing_count)
start_app
wait_for 20 sh -c "[ \$(grep -c 'Routing system audio through Tonelynx' /tmp/app.log) -gt $BEFORE ]"
sleep 2
expect "switched off, no Tonelynx Microphone is created" [ "$(source_count tonelynx_mic)" -eq 0 ]
expect "and the default microphone is left alone" default_source_is mic_builtin
expect "and no microphone thread runs (it costs nothing)" sh -c "! grep -qx tonelynx-mic /proc/$APP/task/*/comm"
expect "the check for a crash's leftovers has ended too" wait_for 5 sh -c "! grep -qx tonelynx-mic-cle /proc/$APP/task/*/comm"
paplay /tmp/music.wav & MUSIC=$!
sleep 1
MUSIC_CPU=$(app_cpu "$APP" 4)
kill "$MUSIC" 2>/dev/null; wait "$MUSIC" 2>/dev/null
echo "    Tonelynx with music playing, microphone off: $MUSIC_CPU ms of CPU per second"
ADDED=$(python3 -c "import sys; print(round(float(sys.argv[1]) - float(sys.argv[2]), 1))" "${BOTH_CPU:-999}" "${MUSIC_CPU:-0}")
echo "    so the microphone adds $ADDED ms of CPU per second"
expect "the microphone adds under $((CPU_LIMIT / 10))% of a core to Tonelynx" below "$ADDED" "$CPU_LIMIT"
kill -TERM "$APP"; wait_for 5 sh -c "! kill -0 $APP 2>/dev/null"

echo; echo "=== 12. No errors"
log_errors() { awk -v a="$LOG_BREAK_FROM" -v b="$LOG_BREAK_TO" '(NR <= a || NR > b) && /\]\[ERROR\]|panicked/' /tmp/app.log; }
ERRORS=$(log_errors)
[ -n "$ERRORS" ] && echo "$ERRORS" | sed 's/^/    /' | head -20
expect "Tonelynx logged no errors (outside the deliberate server failures)" [ -z "$ERRORS" ]
expect "and never crashed (no panic anywhere in the run)" sh -c "! grep -q panicked /tmp/app.log"

echo; echo "=== app log (warnings and routing events)"
grep -E "WARN|ERROR|Routing|Playing to|Removing leftover|default changed|Received signal|skipping|icrophone" /tmp/app.log | sed 's/^/  /' | tail -40
echo; echo "RESULT ($MODE): $PASS passed, $FAIL failed"
[ "$FAIL" -eq 0 ]
