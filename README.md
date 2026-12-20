<div align="center">

<img src="src-tauri/icons/icon.svg" width="96" alt="">

# FXSound for Linux

System-wide equalizer and sound enhancer for the Linux desktop, with microphone noise suppression.<br>
A 10-band EQ, bass boost, surround and presets for every app, and a cleaner voice on calls.

<a href="https://snapcraft.io/fxsound-linux"><img alt="Get it from the Snap Store" src="https://snapcraft.io/static/images/badges/en/snap-store-black.svg" height="48"></a>

[Website](https://fxsound-linux.pages.dev) · [Download](https://fxsound-linux.pages.dev/download/) · [EQ Lab](https://fxsound-linux.pages.dev/eq/) · [Features](https://fxsound-linux.pages.dev/features/) · [Help](https://fxsound-linux.pages.dev/help/) · [Changelog](CHANGELOG.md)

[![Latest release](https://img.shields.io/github/v/release/Raul909/FXSound_For_Linux?color=e63462&label=release)](https://github.com/Raul909/FXSound_For_Linux/releases/latest)
[![Snap Store](https://snapcraft.io/fxsound-linux/badge.svg)](https://snapcraft.io/fxsound-linux)
[![CI](https://github.com/Raul909/FXSound_For_Linux/actions/workflows/ci.yml/badge.svg)](https://github.com/Raul909/FXSound_For_Linux/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

</div>

<p align="center">
  <img src="docs/screenshots/equalizer.png" width="32%" alt="The Equalizer tab: ten faders on the Music preset under a live spectrum">
  <img src="docs/screenshots/effects.png" width="32%" alt="The Effects tab: Fidelity, Ambiance, Dynamic Boost, 3D Surround and HyperBass">
  <img src="docs/screenshots/microphone.png" width="32%" alt="The Microphone tab: noise suppression modes from Off to Voice isolation, with live meters">
</p>

FXSound adds an output device called **FXSound** and makes it the default, so everything your desktop plays (the browser, your music player, games, calls) goes through its equalizer and effects on the way to your speakers or headphones. Switch on the microphone and it also adds an **FXSound Microphone**: your voice with the background noise taken out, for Discord, Zoom, Meet and every other app. Quit it and your audio is back exactly as it was.

## Install

| Package | How | For |
|---|---|---|
| **Snap** (updates itself) | `sudo snap install fxsound-linux` | Any distro with PipeWire |
| **.deb** | [Latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest) | Ubuntu, Debian, Linux Mint, Pop!_OS |
| **.rpm** | [Latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest) | Fedora, RHEL, openSUSE |
| **AppImage** | [Latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest) | Arch, Manjaro, CachyOS, anything else |
| **Flatpak** | [Latest release](https://github.com/Raul909/FXSound_For_Linux/releases/latest), then `flatpak install --user ./fxsound-linux.flatpak` | Any distro with Flatpak ([details](GUIDE.md#flatpak-any-distro-with-flatpak)) |

The Snap needs PipeWire, the default on Ubuntu 22.10 and newer, Fedora, Linux Mint 22 and most current distros. On Ubuntu 22.04 and Linux Mint 21, which run PulseAudio, use the `.deb`. On some systems the Snap also needs `sudo snap connect fxsound-linux:audio-record` once.

Exact commands for each distro are on the [download page](https://fxsound-linux.pages.dev/download/).

## What it does

- 10-band equalizer, 32 Hz to 16 kHz, ±12 dB per band. Moving a fader never clicks.
- Five effects: Fidelity, Ambiance, Dynamic Boost, 3D Surround and HyperBass, followed by a limiter so the output never clips.
- Ten presets: Music, Movies, Gaming, Podcast, Bass Boost, Vocal Boost, Deep Bass, Treble Boost, Night Mode and Flat.
- A bypass button for quick before-and-after comparisons.
- Your own presets: save them, and share them as a file or a link.
- Microphone noise suppression for calls, in four modes like Discord's: Off, Light, Standard (RNNoise) and Voice isolation, plus Auto volume and Hear yourself.
- Follows your output device and hot-plugged headphones. Volume keys keep working.
- Keeps running from the tray with its window closed, and can start at login.
- English, Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語 and 简体中文.
- No account, no ads, no telemetry.

Design a preset in your browser, hear it on your own music and share it in the [EQ Lab](https://fxsound-linux.pages.dev/eq/). The [features page](https://fxsound-linux.pages.dev/features/) explains what each effect does and lists every preset's settings. [How it compares](https://fxsound-linux.pages.dev/compare/) with EasyEffects, JamesDSP and the other Linux equalizers.

## How it works

```
apps ──▶ FXSound device ──▶ EQ ▶ effects ▶ limiter ──▶ speakers / headphones
```

FXSound loads a null sink, makes it the default output, records its monitor and plays the processed audio to your real device, so each sound reaches the speakers exactly once. When it quits it removes the sink and restores your previous default.

The audio engine is Rust ([`audio.rs`](src-tauri/src/audio.rs)), and the audio-server connection ([`pulse.rs`](src-tauri/src/pulse.rs)) runs on its own thread, so a slow or restarting server never freezes the window. The window is a Tauri app and can be closed without stopping the audio.

Every pull request runs end-to-end tests against real PipeWire and PulseAudio servers on Ubuntu 22.04, Ubuntu 24.04 and Arch ([`tests/audio-routing`](tests/audio-routing)), and launches the Snap under strict confinement.

## Help

- **No sound after FXSound was killed:** start FXSound again and it cleans up, or pick your speakers in the sound settings.
- **"Waiting for the audio server…":** check that `pactl info` works.
- **Anything else:** see the [help page](https://fxsound-linux.pages.dev/help/), then [open an issue](https://github.com/Raul909/FXSound_For_Linux/issues) with the output of `fxsound-linux` run from a terminal.

## Build from source

Rust (stable), Node.js 20+, and the WebKitGTK 4.1, GTK 3 and PulseAudio development packages. On Debian or Ubuntu:

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libpulse-dev build-essential pkg-config

git clone https://github.com/Raul909/FXSound_For_Linux.git
cd FXSound_For_Linux
npm install
npm run tauri:dev     # run with hot reload
npm run tauri:build   # AppImage, .deb and .rpm
```

Fedora and Arch package names are in the [guide](GUIDE.md#build-from-source).

## Contributing

Bug reports, presets, translations, packaging and code are welcome; start with [CONTRIBUTING.md](CONTRIBUTING.md). Releases are cut from tags and publish to GitHub, the Snap Store and the website in one go ([DEPLOYMENT.md](DEPLOYMENT.md)).

Thanks to the people whose code is in FXSound for Linux: [@Davicjc](https://github.com/Davicjc) (configuration export and import, #520) and [@lcaohoanq](https://github.com/lcaohoanq) (the layout for large windows and tiling window managers, #532). The full list is on the [contributors page](https://github.com/Raul909/FXSound_For_Linux/graphs/contributors). Thanks too to everyone who reports bugs and plans features in the issues; the [changelog](CHANGELOG.md) names them.

## License

[MIT](LICENSE). FXSound for Linux is an independent project inspired by [FXSound](https://www.fxsound.com) for Windows. It is not affiliated with or endorsed by FXSound Ltd., and its audio engine is a separate implementation.
