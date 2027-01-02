# Tonelynx — Comprehensive Guide

## Features

- **10-Band Parametric Equalizer** — biquad peak filters from 32Hz to 16kHz, ±12dB per band
- **5 Audio Effects** — Fidelity, Ambiance, Dynamic Boost, 3D Surround, HyperBass
- **10 Built-in Presets** — Music, Movies, Gaming, Podcast, Bass Boost, Vocal Boost, Deep Bass, Treble Boost, Night Mode, Flat
- **Real-time Audio Visualizer** — canvas-based FFT spectrum of the processed audio
- **System-wide processing** — adds a "Tonelynx" output device; everything your system plays goes through it, exactly once (PipeWire or PulseAudio)
- **Follows your devices** — pick an output in Tonelynx or in your sound settings, plug in headphones; Tonelynx plays wherever you choose
- **Remembers your settings** — EQ, effects, preset, power state and output device
- **Power Toggle** — instant bypass: audio keeps playing, unprocessed
- **Your own presets** — save the current sound under a name (⋯ beside Preset → Save as preset), import and export preset files, and copy a share link that opens in the [EQ Lab](https://tonelynx.pages.dev/eq/)
- **Configuration file** — Settings → Configuration file exports the EQ, effects, your presets and the app's options, and imports them on another computer
- **Microphone noise suppression** — Microphone tab → Process my microphone adds a "Tonelynx Microphone" with the background noise removed: Off, Light, Standard (RNNoise) or Voice isolation, plus Auto volume and Hear yourself
- **Runs in the background** — close the window and processing continues; the tray icon reopens it, toggles processing or quits
- **Start at login** — in the background, without the window (`tonelynx --background`)
- **13 languages** — English (default), Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, Tiếng Việt, 日本語, 简体中文
- **Battery friendly** — the visualizer pauses in silence and whenever the window is hidden or minimized, Wayland included, and can be switched off
- **Dark and light themes** — black and red, or a light one; the sun and moon switch at the top of the window changes between them
- **Keyboard Accessible** — full keyboard navigation with ARIA roles on all sliders
- **Native Linux App** — built with Tauri (Rust + React) for low resource usage

---

## Requirements

- **Linux** — Any distro with a modern desktop environment
- **Audio System** — PulseAudio or PipeWire (with PulseAudio compatibility layer)
  - Most modern distros ship with PipeWire by default (Ubuntu 22.10+, Fedora 34+, Arch)
  - Older distros use PulseAudio natively — both work with the AppImage, .deb and .rpm
  - The **Snap** needs PipeWire: Ubuntu's PulseAudio only lets snaps play and record, not add the Tonelynx device
- **Architecture** — x86_64 (amd64)

---

## Download & Install Details

### Debian / Ubuntu / Pop!_OS / Mint

```bash
wget https://github.com/Raul909/Tonelynx/releases/latest/download/tonelynx_2.1.0_amd64.deb
sudo apt install ./tonelynx_2.1.0_amd64.deb
```

### Fedora / RHEL / openSUSE

```bash
wget https://github.com/Raul909/Tonelynx/releases/latest/download/tonelynx-2.1.0-1.x86_64.rpm
sudo dnf install ./tonelynx-2.1.0-1.x86_64.rpm   # openSUSE: sudo zypper install ./tonelynx-2.1.0-1.x86_64.rpm
```

### Snap (systems running PipeWire)

```bash
sudo snap install tonelynx
sudo snap connect tonelynx:audio-record   # needed on some systems to process system audio
```

The snap works where the audio server is PipeWire: Ubuntu 22.10 and newer,
Fedora, Linux Mint 22 and most current distros. On Ubuntu 22.04, Linux Mint 21
and other systems running Ubuntu's PulseAudio, the snap can't add the Tonelynx
device (the app says so in its window); use the AppImage or `.deb` instead.
`pactl info | grep "Server Name"` shows which server you run.

### AppImage (any distro, Arch and Manjaro included)

```bash
wget https://github.com/Raul909/Tonelynx/releases/latest/download/tonelynx_2.1.0_amd64.AppImage
chmod +x tonelynx_2.1.0_amd64.AppImage
./tonelynx_2.1.0_amd64.AppImage
```

### Coming from FXSound for Linux?

That was this app's old name. Your settings and presets come with you:

- **`.deb` or `.rpm`:** install the new package as above. It replaces the old
  one, and the first start takes over your settings, presets and "Start at
  login".
- **AppImage:** start the new one; it takes over the same way. Then delete the
  old file.
- **Snap or Flatpak:** these can't read each other's settings. In the old app,
  use **Settings → Configuration file → Export…**, then **Quit FXSound** below
  it. Install one of the packages above, and use **Import…** there. Then remove
  the old one:
  `sudo snap remove fxsound-linux`, or
  `flatpak uninstall --user com.fxsound.linux`.

Preset files, configuration files and share links from the old app still work.

---

## How It Works

While Tonelynx runs, it adds an output device called **Tonelynx** and makes it
your default, so applications play into it. Tonelynx processes that audio and
plays the result on your real speakers or headphones — the device chosen in
Tonelynx's **Output Device** menu. Choosing a device in your desktop's sound
settings, or plugging in headphones, moves Tonelynx's output there too.

Because applications play into Tonelynx rather than straight to the speakers,
you always hear each sound once. When Tonelynx quits, the Tonelynx device is
removed and your previous output becomes the default again. The power button
is a bypass: audio keeps flowing, unprocessed.

---

## Build from Source

Install [Node.js 24](https://nodejs.org/) and [Bun](https://bun.com/docs/installation)
before following the steps for your distribution. Use the Bun version listed
in the `packageManager` field of `package.json`.

### Ubuntu / Debian

```bash
# Install system dependencies
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libpulse-dev build-essential curl wget pkg-config

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Clone and build
git clone https://github.com/Raul909/Tonelynx.git
cd Tonelynx
bun install --frozen-lockfile
bun run tauri:dev       # Development mode (hot reload)
# bun run tauri:build   # Production binary (output in src-tauri/target/release)
```

### Fedora / RHEL

```bash
# Install system dependencies
sudo dnf install webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel \
  librsvg2-devel pulseaudio-libs-devel gcc pkg-config

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Clone and build
git clone https://github.com/Raul909/Tonelynx.git
cd Tonelynx
bun install --frozen-lockfile
bun run tauri:dev
```

### Arch Linux / Manjaro

```bash
# Install system dependencies
sudo pacman -S webkit2gtk-4.1 gtk3 libappindicator-gtk3 librsvg libpulse \
  base-devel curl wget pkg-config

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Clone and build
git clone https://github.com/Raul909/Tonelynx.git
cd Tonelynx
bun install --frozen-lockfile
bun run tauri:dev
```

---

## Tech Stack

| Technology | Purpose |
|------------|---------|
| Tauri 2.0  | Native app framework |
| Rust       | Audio processing backend |
| React 19   | UI framework |
| Vite       | Build tool |
| Bun        | Dependency installation and package scripts |
| PulseAudio | Linux audio system integration |
| RustFFT    | Real-time spectrum analysis |

---

## Architecture

- **Frontend** (`src/`) — React 19 with `useCallback`/`useMemo` throughout; canvas-based visualizer drawn at up to 30 fps
- **DSP** (`src-tauri/src/audio.rs`) — biquad IIR filters per EQ band, the effects chain and limiter, FFT via RustFFT
- **Routing** (`src-tauri/src/pulse.rs`) — creates the Tonelynx device, records its monitor and plays to the chosen output; one dedicated thread owns all audio-server communication, with every wait time-limited
- **Settings** (`src-tauri/src/settings.rs`) — `~/.config/io.github.raul909.tonelynx/settings.json`
- **IPC** — Tauri `invoke()` calls: `set_eq_band`, `set_effect`, `apply_preset_state`, `set_power`, `get_settings`, `get_audio_status`, `set_output_device`, `get_visualizer_data`; routing changes arrive as `audio-status` events

---

## Troubleshooting

### "404 Not Found" when downloading

Make sure you're downloading from the [latest release page](https://github.com/Raul909/Tonelynx/releases/latest). The download URLs contain the version number — if a newer version is released, old URLs may stop working.

### No sound after Tonelynx crashed or was killed

Tonelynx removes its device when it quits. If it was killed outright, the
Tonelynx device can be left as your default output with nothing behind it.
Start Tonelynx again (it cleans up), choose your speakers in the sound settings,
or run:

```bash
pactl unload-module $(pactl list short modules | awk '/sink_name=tonelynx_sink/{print $1}')
```

(From a source checkout, `./scripts/reset-audio.sh` does the same.)

### Status bar says "Waiting for the audio server…"

Tonelynx can't reach PipeWire/PulseAudio and keeps retrying.

- Check the server is running: `pactl info`
- PipeWire: `systemctl --user restart pipewire pipewire-pulse wireplumber`
- Snap: allow recording with `sudo snap connect tonelynx:audio-record`

### Snap says "PulseAudio doesn't allow this in a snap"

Your system runs Ubuntu's PulseAudio, which lets snaps play and record but not
add audio devices, and Tonelynx works by adding one. No snap permission changes
that. Install the AppImage, `.deb` or `.rpm` instead, or switch the system to
PipeWire (the default from Ubuntu 22.10 on).

### Sound comes from the wrong device

Choose the device in Tonelynx's **Output Device** menu, or in your desktop's
sound settings — Tonelynx follows either and remembers the choice. Apps you
explicitly sent to a specific device (e.g. in `pavucontrol`) stay there and
bypass Tonelynx.

### Hyprland, Omarchy, sway and i3

A tiling window manager sets the window's size, and Tonelynx scales to fill it.
A tall tile gets one column. A wide one puts the controls and the spectrum
beside the tabs, and a large wide one (a full tile on a laptop or desktop
screen) moves the spectrum up beside the controls and gives the tabs the full
width. If the panel stays small in the middle of a large tile, update to the
latest release ([#529](https://github.com/Raul909/Tonelynx/issues/529)).

If you'd rather have a small floating window, press `Super`+`T` on Omarchy, or
add a window rule. In `~/.config/hypr/hyprland.lua` (Hyprland with a Lua
configuration, Omarchy included):

```lua
hl.window_rule({
    match = { class = "(?i)tonelynx" },
    float = true,
    center = true,
    size = { 520, 690 },
})
```

In sway's configuration:

```
for_window [app_id="tonelynx"] floating enable
```

### AppImage shows a blank window

Older AppImages aborted on Arch-based distros with a current Mesa, with
`Could not create default EGL display: EGL_BAD_PARAMETER` in the terminal
([#516](https://github.com/Raul909/Tonelynx/issues/516)). Update to the
latest release. If the window is still blank, run the AppImage from a terminal
and open an issue with the output.

### The window freezes or stays blank after turning on GPU rendering

**Settings → GPU rendering** draws the window on the graphics card. If the
window then fails to start, Tonelynx notices on the next launch and goes back
to software rendering by itself. If the window opens but freezes, quit
Tonelynx from the tray (or `pkill tonelynx`) and start it once with
software rendering forced, then turn the option off. It stays off for the
next launches:

```bash
LIBGL_ALWAYS_SOFTWARE=1 tonelynx
```

Or, with Tonelynx stopped, set `"gpu_rendering": false` in
`~/.config/io.github.raul909.tonelynx/settings.json` (for the Snap,
`~/snap/tonelynx/current/.config/io.github.raul909.tonelynx/settings.json`).

### AppImage won't launch

```bash
# Make it executable
chmod +x tonelynx_*.AppImage

# If you get a FUSE error on newer distros:
sudo apt install libfuse2    # Ubuntu 22.04+
# or extract and run directly:
./tonelynx_*.AppImage --appimage-extract
./squashfs-root/AppRun
```

### Reporting a bug

Run `tonelynx` from a terminal and include its output, or attach the log
from `~/.local/share/io.github.raul909.tonelynx/logs/`.

### Build errors

- Make sure all system dependencies are installed (see [Build from Source](#build-from-source))
- Ensure Rust is up to date: `rustup update`
- Check Node.js 24 and Bun with `node --version` and `bun --version`.
- Clear build cache: `cd src-tauri && cargo clean && cd .. && bun run tauri:build`

---

## FAQ

**Is this made by FxSound?**
No. This is an independent open-source project inspired by FxSound for Windows. It is not affiliated with or endorsed by FxSound.

**Does this actually process my system audio?**
Yes. Everything your system plays goes through the Tonelynx output device and is processed in real time with the EQ and effects. See [How It Works](#how-it-works).

**What Linux distros does this work on?**
Any distro with PulseAudio or PipeWire — Ubuntu, Arch, Fedora, Debian, Mint, Pop!_OS, Manjaro, and more.

**Is it free?**
Yes, completely free and open-source (MIT license).

**I closed the window — is Tonelynx still running?**
Where your desktop shows tray icons (Ubuntu, KDE, Cinnamon, XFCE, MATE, Budgie), yes: closing keeps your sound enhanced, and the Tonelynx tray icon reopens the window, switches processing on or off, or quits. On plain GNOME there is no tray, so closing quits unless you turn on **Settings → Keep running when closed**; then open Tonelynx from the app menu to bring the window back. **Settings → Quit Tonelynx** always quits.

**Does Tonelynx drain my battery?**
Since version 1.3 the visualizer stops in silence, when bypassed and when the window is hidden, minimized or covered, and draws at half rate while another window has focus. Closed into the background, Tonelynx has no window at all, so only the audio engine runs. **Settings → Visualizer** turns the spectrum off completely.

**How do I start Tonelynx when I log in?**
**Settings → Start at login.** It adds `tonelynx.desktop` to `~/.config/autostart` (for the Snap, to `~/snap/tonelynx/current/.config/autostart`, from where snapd starts it) and starts in the background.

**How do I share a preset?**
Choose ⋯ beside Preset. **Export preset…** writes a small `.tonelynx-preset.json` file; **Copy share link** gives a web address that opens the curve in the [EQ Lab](https://tonelynx.pages.dev/eq/), where it can be heard in a browser and downloaded. **Import preset…** adds someone else's file under "Your presets". A preset file is JSON:

```json
{ "format": "tonelynx-preset", "version": 1, "name": "Late night",
  "eq": [2, 2, 1, 0, -2, -2, -1, 0, 1, 2],
  "effects": { "fidelity": 55, "ambiance": 60, "dynamic": 35, "surround": 40, "bass": 30 } }
```

**How does the microphone processing work?**
Microphone tab → **Process my microphone**. Tonelynx records your real microphone, removes the noise, and plays the result into an internal sink whose monitor becomes the **Tonelynx Microphone**, which it makes the default input. Discord, Zoom and browsers then use it automatically; in apps that let you pick, choose "Tonelynx Microphone" or "Default", and turn off the app's own noise suppression so your voice isn't processed twice. Switching it off, or quitting, gives the system its microphone back: the default from before Tonelynx, or the one you picked in the system settings since. If you unplug every microphone, the tab says so and the Tonelynx Microphone stays, silent, until one is plugged in again. Importing a configuration file never switches the microphone on or off. In the Snap, recording may need `sudo snap connect tonelynx:audio-record` once.

**Can I change the language?**
**Settings → Language.** English is the default. Translations live in `src/i18n.js` (window) and `src-tauri/src/tray.rs` (tray menu); corrections are welcome.

**Can I change the visualizer colors or theme?**
Click the sun and moon switch at the top right of the controls to change between the dark theme (the default) and the light one. Tonelynx remembers your choice. The title bar and the selectors' lists follow it where GTK draws them. Custom themes and colors are not supported; both themes are defined at the top of `src/index.css`.

---

## License

MIT © 2025 — Free to use, modify, and distribute.
