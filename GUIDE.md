# FXSound for Linux — Comprehensive Guide

## Features

- **10-Band Parametric Equalizer** — biquad peak filters from 32Hz to 16kHz, ±12dB per band
- **5 Audio Effects** — Fidelity, Ambiance, Dynamic Boost, 3D Surround, HyperBass
- **10 Built-in Presets** — Music, Movies, Gaming, Podcast, Bass Boost, Vocal Boost, Deep Bass, Treble Boost, Night Mode, Flat
- **Real-time Audio Visualizer** — canvas-based FFT spectrum of the processed audio
- **System-wide processing** — adds an "FXSound" output device; everything your system plays goes through it, exactly once (PipeWire or PulseAudio)
- **Follows your devices** — pick an output in FXSound or in your sound settings, plug in headphones; FXSound plays wherever you choose
- **Remembers your settings** — EQ, effects, preset, power state and output device
- **Power Toggle** — instant bypass: audio keeps playing, unprocessed
- **Your own presets** — save the current sound under a name (⋯ beside Preset → Save as preset), import and export preset files, and copy a share link that opens in the [EQ Lab](https://fxsound-linux.pages.dev/eq/)
- **Configuration file** — Settings → Configuration file exports the EQ, effects, your presets and the app's options, and imports them on another computer
- **Microphone noise suppression** — Microphone tab → Process my microphone adds an "FXSound Microphone" with the background noise removed: Off, Light, Standard (RNNoise) or Voice isolation, plus Auto volume and Hear yourself
- **Runs in the background** — close the window and processing continues; the tray icon reopens it, toggles processing or quits
- **Start at login** — in the background, without the window (`fxsound-linux --background`)
- **12 languages** — English (default), Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語, 简体中文
- **Battery friendly** — the visualizer pauses in silence and whenever the window is hidden or minimized, Wayland included, and can be switched off
- **Authentic FXSound Dark UI** — black and red theme matching the original Windows app
- **Keyboard Accessible** — full keyboard navigation with ARIA roles on all sliders
- **Native Linux App** — built with Tauri (Rust + React) for low resource usage

---

## Requirements

- **Linux** — Any distro with a modern desktop environment
- **Audio System** — PulseAudio or PipeWire (with PulseAudio compatibility layer)
  - Most modern distros ship with PipeWire by default (Ubuntu 22.10+, Fedora 34+, Arch)
  - Older distros use PulseAudio natively — both work with the AppImage, .deb and .rpm
  - The **Snap** needs PipeWire: Ubuntu's PulseAudio only lets snaps play and record, not add the FXSound device
- **Architecture** — x86_64 (amd64)

---

## Download & Install Details

### Debian / Ubuntu / Pop!_OS / Mint

```bash
wget https://github.com/Raul909/FXSound_For_Linux/releases/latest/download/fxsound-linux_1.6.0_amd64.deb
sudo apt install ./fxsound-linux_1.6.0_amd64.deb
```

### Fedora / RHEL / openSUSE

```bash
wget https://github.com/Raul909/FXSound_For_Linux/releases/latest/download/fxsound-linux-1.6.0-1.x86_64.rpm
sudo dnf install ./fxsound-linux-1.6.0-1.x86_64.rpm   # openSUSE: sudo zypper install ./fxsound-linux-1.6.0-1.x86_64.rpm
```

### Snap (systems running PipeWire)

```bash
sudo snap install fxsound-linux
sudo snap connect fxsound-linux:audio-record   # needed on some systems to process system audio
```

The snap works where the audio server is PipeWire: Ubuntu 22.10 and newer,
Fedora, Linux Mint 22 and most current distros. On Ubuntu 22.04, Linux Mint 21
and other systems running Ubuntu's PulseAudio, the snap can't add the FXSound
device (the app says so in its window); use the AppImage or `.deb` instead.
`pactl info | grep "Server Name"` shows which server you run.

### AppImage (any distro, including Arch, Manjaro and CachyOS)

```bash
wget https://github.com/Raul909/FXSound_For_Linux/releases/latest/download/fxsound-linux_1.6.0_amd64.AppImage
chmod +x fxsound-linux_1.6.0_amd64.AppImage
./fxsound-linux_1.6.0_amd64.AppImage
```

There is no AUR package yet; on Arch use the AppImage or build from source.

### Flatpak (any distro with Flatpak)

```bash
wget https://github.com/Raul909/FXSound_For_Linux/releases/latest/download/fxsound-linux.flatpak
flatpak install --user ./fxsound-linux.flatpak
flatpak run com.fxsound.linux
```

If the GNOME runtime it needs isn't installed, `flatpak install` gets it from
Flathub; say yes when it asks to add Flathub. The Flatpak works with PipeWire
and PulseAudio, and has no network access. It isn't on Flathub yet, so it
doesn't update itself: install a newer `fxsound-linux.flatpak` over it.

Its settings are separate from a `.deb`, `.rpm` or AppImage install. To bring
yours along, use **Settings → Configuration file → Export…** there and
**Import…** in the Flatpak. Logs are in `~/.var/app/com.fxsound.linux/data/com.fxsound.linux/logs/`.

To remove it: `flatpak uninstall --user com.fxsound.linux`.

---

## How It Works

While FXSound runs, it adds an output device called **FXSound** and makes it
your default, so applications play into it. FXSound processes that audio and
plays the result on your real speakers or headphones — the device chosen in
FXSound's **Output Device** menu. Choosing a device in your desktop's sound
settings, or plugging in headphones, moves FXSound's output there too.

Because applications play into FXSound rather than straight to the speakers,
you always hear each sound once. When FXSound quits, the FXSound device is
removed and your previous output becomes the default again. The power button
is a bypass: audio keeps flowing, unprocessed.

---

## Build from Source

### Ubuntu / Debian

```bash
# Install system dependencies
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libpulse-dev build-essential curl wget pkg-config

# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Clone and build
git clone https://github.com/Raul909/FXSound_For_Linux.git
cd FXSound_For_Linux
npm install
npm run tauri:dev       # Development mode (hot reload)
# npm run tauri:build   # Production binary (output in src-tauri/target/release)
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
git clone https://github.com/Raul909/FXSound_For_Linux.git
cd FXSound_For_Linux
npm install
npm run tauri:dev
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
git clone https://github.com/Raul909/FXSound_For_Linux.git
cd FXSound_For_Linux
npm install
npm run tauri:dev
```

---

## Tech Stack

| Technology | Purpose |
|------------|---------|
| Tauri 2.0  | Native app framework |
| Rust       | Audio processing backend |
| React 19   | UI framework |
| Vite       | Build tool |
| PulseAudio | Linux audio system integration |
| RustFFT    | Real-time spectrum analysis |

---

## Architecture

- **Frontend** (`src/`) — React 19 with `useCallback`/`useMemo` throughout; canvas-based visualizer drawn at up to 30 fps
- **DSP** (`src-tauri/src/audio.rs`) — biquad IIR filters per EQ band, the effects chain and limiter, FFT via RustFFT
- **Routing** (`src-tauri/src/pulse.rs`) — creates the FXSound device, records its monitor and plays to the chosen output; one dedicated thread owns all audio-server communication, with every wait time-limited
- **Settings** (`src-tauri/src/settings.rs`) — `~/.config/com.fxsound.linux/settings.json`
- **IPC** — Tauri `invoke()` calls: `set_eq_band`, `set_effect`, `apply_preset_state`, `set_power`, `get_settings`, `get_audio_status`, `set_output_device`, `get_visualizer_data`; routing changes arrive as `audio-status` events

---

## Troubleshooting

### "404 Not Found" when downloading

Make sure you're downloading from the [latest release page](https://github.com/Raul909/FXSound_For_Linux/releases/latest). The download URLs contain the version number — if a newer version is released, old URLs may stop working.

### No sound after FXSound crashed or was killed

FXSound removes its device when it quits. If it was killed outright, the
FXSound device can be left as your default output with nothing behind it.
Start FXSound again (it cleans up), choose your speakers in the sound settings,
or run:

```bash
pactl unload-module $(pactl list short modules | awk '/sink_name=fxsound_sink/{print $1}')
```

(From a source checkout, `./scripts/reset-audio.sh` does the same.)

### Status bar says "Waiting for the audio server…"

FXSound can't reach PipeWire/PulseAudio and keeps retrying.

- Check the server is running: `pactl info`
- PipeWire: `systemctl --user restart pipewire pipewire-pulse wireplumber`
- Snap: allow recording with `sudo snap connect fxsound-linux:audio-record`

### Snap says "PulseAudio doesn't allow this in a snap"

Your system runs Ubuntu's PulseAudio, which lets snaps play and record but not
add audio devices, and FXSound works by adding one. No snap permission changes
that. Install the AppImage, `.deb` or `.rpm` instead, or switch the system to
PipeWire (the default from Ubuntu 22.10 on).

### Sound comes from the wrong device

Choose the device in FXSound's **Output Device** menu, or in your desktop's
sound settings — FXSound follows either and remembers the choice. Apps you
explicitly sent to a specific device (e.g. in `pavucontrol`) stay there and
bypass FXSound.

### Hyprland, Omarchy, sway and i3

A tiling window manager sets the window's size, and FXSound scales to fill it.
A tall tile gets one column. A wide one puts the controls and the spectrum
beside the tabs, and a large wide one (a full tile on a laptop or desktop
screen) moves the spectrum up beside the controls and gives the tabs the full
width. If the panel stays small in the middle of a large tile, update to the
latest release ([#529](https://github.com/Raul909/FXSound_For_Linux/issues/529)).

If you'd rather have a small floating window, press `Super`+`T` on Omarchy, or
add a window rule. In `~/.config/hypr/hyprland.lua` (Hyprland with a Lua
configuration, Omarchy included):

```lua
hl.window_rule({
    match = { class = "(?i)fxsound-linux" },
    float = true,
    center = true,
    size = { 520, 690 },
})
```

In sway's configuration:

```
for_window [app_id="fxsound-linux"] floating enable
```

### AppImage shows a blank window

Older AppImages aborted on Arch-based distros with a current Mesa, with
`Could not create default EGL display: EGL_BAD_PARAMETER` in the terminal
([#516](https://github.com/Raul909/FXSound_For_Linux/issues/516)). Update to the
latest release. If the window is still blank, run the AppImage from a terminal
and open an issue with the output.

### AppImage won't launch

```bash
# Make it executable
chmod +x fxsound-linux_*.AppImage

# If you get a FUSE error on newer distros:
sudo apt install libfuse2    # Ubuntu 22.04+
# or extract and run directly:
./fxsound-linux_*.AppImage --appimage-extract
./squashfs-root/AppRun
```

### Flatpak window stays empty, or takes 25 seconds to open

A Flatpak asks the desktop's portal service (xdg-desktop-portal) for settings
when it starts. If the portal is installed but has no working backend, every
request waits 25 seconds, and the window can stay empty. That can happen on a
window manager set up by hand. FXSound's CI saw this in a headless session.
Install a backend: `xdg-desktop-portal-gtk` works anywhere, and GNOME, KDE and
Hyprland have their own. Then make sure your session gives the portal your
display, with a line in your window manager's config:

```bash
# sway or i3 (~/.config/sway/config, ~/.config/i3/config)
exec dbus-update-activation-environment --systemd DISPLAY WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
# Hyprland (~/.config/hypr/hyprland.conf)
exec-once = dbus-update-activation-environment --systemd DISPLAY WAYLAND_DISPLAY XDG_CURRENT_DESKTOP
```

Log out and back in afterwards. To try it once without editing the config, run
the same command without `exec` in a terminal inside your session, then
restart FXSound.

### Reporting a bug

Run `fxsound-linux` from a terminal and include its output, or attach the log
from `~/.local/share/com.fxsound.linux/logs/`. For the Flatpak, run
`flatpak run com.fxsound.linux`; its log is in
`~/.var/app/com.fxsound.linux/data/com.fxsound.linux/logs/`.

### Build errors

- Make sure all system dependencies are installed (see [Build from Source](#build-from-source))
- Ensure Rust is up to date: `rustup update`
- Ensure Node.js 20+ is installed: `node --version`
- Clear build cache: `cd src-tauri && cargo clean && cd .. && npm run tauri:build`

---

## FAQ

**Is this the official FXSound for Linux?**
No. This is an independent open-source project inspired by FXSound (Windows only).

**Does this actually process my system audio?**
Yes. Everything your system plays goes through the FXSound output device and is processed in real time with the EQ and effects. See [How It Works](#how-it-works).

**What Linux distros does this work on?**
Any distro with PulseAudio or PipeWire — Ubuntu, Arch, Fedora, Debian, Mint, Pop!_OS, Manjaro, and more.

**Is it free?**
Yes, completely free and open-source (MIT license).

**I closed the window — is FXSound still running?**
Where your desktop shows tray icons (Ubuntu, KDE, Cinnamon, XFCE, MATE, Budgie), yes: closing keeps your sound enhanced, and the FXSound tray icon reopens the window, switches processing on or off, or quits. On plain GNOME there is no tray, so closing quits unless you turn on **Settings → Keep running when closed**; then open FXSound from the app menu to bring the window back. **Settings → Quit FXSound** always quits.

**Does FXSound drain my battery?**
Since version 1.3 the visualizer stops in silence, when bypassed and when the window is hidden, minimized or covered, and draws at half rate while another window has focus. Closed into the background, FXSound has no window at all, so only the audio engine runs. **Settings → Visualizer** turns the spectrum off completely.

**How do I start FXSound when I log in?**
**Settings → Start at login.** It adds `fxsound-linux.desktop` to `~/.config/autostart` (for the Snap, to `~/snap/fxsound-linux/current/.config/autostart`, from where snapd starts it) and starts in the background.

**How do I share a preset?**
Choose ⋯ beside Preset. **Export preset…** writes a small `.fxsound-preset.json` file; **Copy share link** gives a web address that opens the curve in the [EQ Lab](https://fxsound-linux.pages.dev/eq/), where it can be heard in a browser and downloaded. **Import preset…** adds someone else's file under "Your presets". A preset file is JSON:

```json
{ "format": "fxsound-linux-preset", "version": 1, "name": "Late night",
  "eq": [2, 2, 1, 0, -2, -2, -1, 0, 1, 2],
  "effects": { "fidelity": 55, "ambiance": 60, "dynamic": 35, "surround": 40, "bass": 30 } }
```

**How does the microphone processing work?**
Microphone tab → **Process my microphone**. FXSound records your real microphone, removes the noise, and plays the result into an internal sink whose monitor becomes the **FXSound Microphone**, which it makes the default input. Discord, Zoom and browsers then use it automatically; in apps that let you pick, choose "FXSound Microphone" or "Default", and turn off the app's own noise suppression so your voice isn't processed twice. Switching it off, or quitting, gives the system its microphone back: the default from before FXSound, or the one you picked in the system settings since. If you unplug every microphone, the tab says so and the FXSound Microphone stays, silent, until one is plugged in again. Importing a configuration file never switches the microphone on or off. In the Snap, recording may need `sudo snap connect fxsound-linux:audio-record` once.

**Can I change the language?**
**Settings → Language.** English is the default. Translations live in `src/i18n.js` (window) and `src-tauri/src/tray.rs` (tray menu); corrections are welcome.

**Can I change the visualizer colors or theme?**
The app uses the authentic FXSound dark theme with red accents. Custom themes are not yet supported but are being considered for future releases.

---

## License

MIT © 2025 — Free to use, modify, and distribute.
