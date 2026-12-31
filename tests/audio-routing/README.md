# Audio-routing tests

End-to-end checks of how Tonelynx routes system audio, run against a real
PipeWire or PulseAudio server. They exist because both bugs behind 1.1.4's
broken release were invisible to unit tests:

- **#510**: the window froze at launch, blocked on the audio server.
- **#511**: applications kept playing to the speakers while Tonelynx played a
  processed copy into the same speakers and re-recorded it, so audio doubled
  and fed back on itself.

## What is checked

`verify.sh` starts a headless audio session with two fake output devices
("Speakers" and "Headphones", null sinks whose monitors record exactly what
each would play), launches Tonelynx under Xvfb and checks:

1. It creates the Tonelynx device, makes it the default, records its monitor
   and plays to the real device, and the UI thread is never blocked.
2. A probe sound played like any application arrives at the speakers
   **exactly once**, and nothing is still sounding after it ends (no
   feedback). `analyze.py` cross-correlates the recording with the probe, so
   every copy of the sound appears as its own peak.
   - The system volume and mute, which now act on the Tonelynx device, still
     reach the speakers.
   - The power button, pressed from the keyboard in the real window, plays
     the sound unprocessed and then processes it again.
3. Picking another device in the system sound settings is followed.
4. Unplugging the device falls back to another, and plugging it back in
   returns to it.
5. A second launch exits and leaves the first running.
6. A clean exit (SIGTERM) removes the Tonelynx device, restores the default
   output and saves the settings. Music that was already playing when
   Tonelynx started moves into it, and moves back when it quits.
7. After a crash (SIGKILL) a relaunch cleans up the leftover device.
8. The audio server restarting underneath Tonelynx is recovered from.
9. A frozen audio server never blocks the UI, and Tonelynx recovers when it
   responds again.
10. Power use and the background mode (#518): in silence the web view stops
    drawing (`webload.py` counts its wake-ups); closing the window quits
    when there is no tray icon, and with "Keep running when closed" on it
    keeps processing audio with no web process at all, and comes back when
    Tonelynx is opened again; `--background` starts without a window.
    `xclose.py` sends the close request a window manager would.
11. The microphone (1.5.0): two fake microphones (a null sink each, its
    monitor remapped into a source, as Tonelynx builds its own) play a person
    reading aloud over fan noise (`mic_analyze.py`, using the public-domain
    recording in `src-tauri/tests/fixtures`). With the microphone switched
    on, the Tonelynx Microphone must appear once and become the default; the
    sound you hear must still be processed; recording the Tonelynx Microphone
    must show the pauses at least 15 dB quieter in Standard and 35 dB in
    Voice isolation with the voice within 4 dB of its level and under 100 ms
    late; Tonelynx must follow a microphone picked in the system settings, and
    give the system its microphone back on quit and after a crash: the default
    from before Tonelynx, never one picked only in Tonelynx. With every
    microphone unplugged it must say so, keep the (silent) Tonelynx Microphone
    and wait without busy-polling the server, then process one plugged back
    in at once. Switched off, it must not touch the microphone at all, except
    to remove a crash's leftover Tonelynx Microphone, and run no microphone
    thread. CPU: while processing a voice, the microphone must cost, and add to
    Tonelynx with music playing, under 6% of a core in a release build (about
    3.5% measured: under 1% for the noise removal, see `cost_of_processing`
    in voice.rs, the rest waking every 10 ms for a low delay) and under 15%
    in a debug build; the music must keep playing through Tonelynx meanwhile.
12. No errors: outside sections 8 and 9, which break the server on purpose,
    the app must log no errors, and it must never panic.

## Running it

These scripts start their own audio server and wipe their runtime directory,
so they refuse to run outside a container or CI. With Docker:

```bash
bun install --frozen-lockfile
bun run build                               # the app embeds the built frontend
tests/audio-routing/run-in-docker.sh pw     # PipeWire 1.0 (Ubuntu 24.04)
tests/audio-routing/run-in-docker.sh pa     # PulseAudio 16 (Ubuntu 24.04)
tests/audio-routing/run-in-docker.sh pa22   # PulseAudio 15.99 (Ubuntu 22.04)
tests/audio-routing/run-in-docker.sh tiles  # the window's layout, see below
```

CI runs all three on every pull request (`.github/workflows/ci.yml`), plus:

- `tests/appimage-arch.sh`: the release AppImage on current Arch Linux. It
  must render its window (#516) and pass this suite on Arch's PipeWire.
- `tests/snap-smoke.sh`: the snap under strict confinement, on PipeWire and
  on Ubuntu 22.04's PulseAudio, whose snap policy keeps it from adding its
  device (it must say so and leave the audio alone).
- `tests/tiling.sh`: the window in sway, a tiling Wayland compositor, at the
  sizes Hyprland and sway tile it to (#529). The panel must fill each tile
  and the status bar must be in view; the screenshots are kept as the
  `tiles` artifact.

`screenshots.sh` captures the README and store screenshots from the real app
in the same container setup; `scripts/compose-screenshots.py` lays them out.
