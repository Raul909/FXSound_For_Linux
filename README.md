<div align="center">

<img src="src-tauri/icons/icon.svg" width="112" alt="">

# FXSound for Linux

An equalizer and effects processor for everything your Linux desktop plays:<br>
the browser, your music player, games and calls. Free and open source.

<a href="https://snapcraft.io/fxsound-linux"><img alt="Get it from the Snap Store" src="https://snapcraft.io/static/images/badges/en/snap-store-black.svg" height="48"></a>

[![Latest release](https://img.shields.io/github/v/release/Raul909/FXSound_For_Linux?color=e63462&label=release)](https://github.com/Raul909/FXSound_For_Linux/releases/latest)
[![Snap Store](https://snapcraft.io/fxsound-linux/badge.svg)](https://snapcraft.io/fxsound-linux)
[![CI](https://github.com/Raul909/FXSound_For_Linux/actions/workflows/ci.yml/badge.svg)](https://github.com/Raul909/FXSound_For_Linux/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

<img src="docs/screenshots/overview.png" width="860" alt="FXSound for Linux: the equalizer tab on the Music preset, and the effects tab">

</div>

## Features

- 10-band equalizer from 32 Hz to 16 kHz, ±12 dB per band.
- Five effects: Fidelity (treble clarity), Ambiance (stereo reverb), Dynamic Boost (compressor), 3D Surround (stereo widening) and HyperBass (bass shelf).
- Ten presets: Music, Movies, Gaming, Podcast, Bass Boost, Vocal Boost, Deep Bass, Treble Boost, Night Mode and Flat. Move any slider to make your own.
- A live spectrum of what you're hearing, after the EQ and effects.
- A power button that bypasses everything, for quick before-and-after comparisons.
- Follows your output: pick speakers or headphones in FXSound or in your system's sound settings, or just plug headphones in.
- Remembers your settings between launches, and can save them to a file to back them up, move them to another computer or share them.
- Runs in the background: close the window and your sound stays enhanced, with a tray icon to reopen it, bypass or quit. It can start at login, without its window.
- Light on the battery: the visualizer pauses in silence and whenever the window is hidden or minimized (Wayland included), and can be turned off.
- In 12 languages: English (default), Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語 and 简体中文.
- Works with PipeWire and PulseAudio. No account, no ads, no telemetry.

## Install

### Snap

```bash
sudo snap install fxsound-linux
sudo snap connect fxsound-linux:audio-record   # needed on some systems
```

The snap needs **PipeWire**, the default on Ubuntu 22.10 and newer, Fedora, Linux Mint 22 and most current distros. Ubuntu's own PulseAudio (Ubuntu 22.04, Linux Mint 21) does not let snaps add an audio device, so use the AppImage or `.deb` there. To see which one you have, run `pactl info | grep "Server Name"`.

### AppImage (any distro, including Arch)

Download `fxsound-linux_*_amd64.AppImage` from the [latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest), then:

```bash
chmod +x fxsound-linux_*_amd64.AppImage
./fxsound-linux_*_amd64.AppImage
```

### Debian, Ubuntu, Mint (.deb) and Fedora, openSUSE (.rpm)

Both are on the [latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest) page and on the [website](https://fxsound-linux.pages.dev). The [guide](GUIDE.md) has the exact commands and troubleshooting.

## How it works

While it runs, FXSound adds an output device called **FXSound** and makes it the default, so applications play into it. FXSound processes that audio and plays the result on your real speakers or headphones:

```
apps ──▶ FXSound device ──▶ EQ ▶ effects ▶ limiter ──▶ speakers / headphones
```

Each sound reaches your speakers exactly once, and your system volume keys keep working. When FXSound quits it removes the device and puts your previous output back.

The window is only a control panel. With **Settings → Keep running when closed** (on by default where your desktop shows tray icons), closing it leaves the audio processing running and ends the window's web process entirely; the tray icon or the app menu opens it again. **Settings → Quit FXSound** stops everything. `fxsound-linux --background` starts without a window, which is what **Start at login** uses.

The audio engine is written in Rust ([`audio.rs`](src-tauri/src/audio.rs)): biquad filters that glide between settings so slider moves don't click, the effects chain, a sample-accurate limiter and an FFT for the spectrum. The routing ([`pulse.rs`](src-tauri/src/pulse.rs)) talks to the audio server from its own thread, so a slow or restarting server never freezes the window.

Every pull request is tested end to end against real PipeWire and PulseAudio servers, on Arch and Ubuntu. The tests cover single playback with no echo, volume and mute, the bypass, device changes and unplugging, crashes, server restarts, and running in the background with the web view idle ([`tests/audio-routing`](tests/audio-routing)). The snap is also built and launched under strict confinement.

## Troubleshooting

- **No sound after FXSound was killed.** Start FXSound again and it cleans up, or pick your speakers in the sound settings. [More in the guide](GUIDE.md#troubleshooting).
- **The status bar says "Waiting for the audio server…"** Check that `pactl info` works.
- **Something else.** Run `fxsound-linux` from a terminal, or grab the log from `~/.local/share/com.fxsound.linux/logs/`, and [open an issue](https://github.com/Raul909/FXSound_For_Linux/issues).

## Build from source

You need Rust (stable), Node.js 20+ and the WebKitGTK, GTK 3 and PulseAudio development packages. On Debian or Ubuntu:

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libpulse-dev build-essential pkg-config

git clone https://github.com/Raul909/FXSound_For_Linux.git
cd FXSound_For_Linux
npm install
npm run tauri:dev     # run with hot reload
npm run tauri:build   # build the AppImage, .deb and .rpm
```

Fedora and Arch package names are in the [guide](GUIDE.md#build-from-source).

## Contributing

Bug reports, presets, packaging for more distros, DSP work and UI fixes are all welcome; see [CONTRIBUTING.md](CONTRIBUTING.md). Releases are automated from tags ([DEPLOYMENT.md](DEPLOYMENT.md)), and the [changelog](CHANGELOG.md) lists what changed in each one.

If FXSound is useful to you, starring the repository helps other people find it.

## About

FXSound for Linux is an independent project inspired by [FXSound](https://www.fxsound.com) for Windows. It is not affiliated with or endorsed by FXSound Ltd., and its audio engine is a separate implementation.

Released under the [MIT License](LICENSE).
