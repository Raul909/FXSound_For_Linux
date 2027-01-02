# Changelog

All notable changes to Tonelynx will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Up to 1.7.1 the app had another name (see 2.0.0). The older entries use the new one, but keep the package and file names of their time.


## [Unreleased]

## [2.1.0] - 2027-01-02

**Tonelynx now speaks Vietnamese.** Your settings and presets carry over from 2.0.0.

### Added
- **Tiếng Việt**, for the window and the tray menu (#551, by @lcaohoanq). Choose it in Settings → Language. That makes 13 languages.

### Fixed
- **The status at the bottom stays on one line in a narrow window.** In some languages, such as Japanese, Chinese, Spanish and Italian, it could wrap and squash its dot.

### Changed
- **Building from source uses [Bun](https://bun.com) instead of npm** (#549, by @lcaohoanq). The commands are in the README and the guide. The packages are the same as before.

## [2.0.0] - 2026-12-31

**A new name: FXSound for Linux is now Tonelynx.** The old name read like an official Linux edition of FxSound, which it never was. It is the same app by the same people, and it stays free and open source. Tonelynx is inspired by FxSound for Windows, and is not affiliated with or endorsed by FxSound.

### Changed
- **Everything has the new name:** the app, its output device and microphone ("Tonelynx" and "Tonelynx Microphone"), the packages (`tonelynx`), the Snap, the [website](https://tonelynx.pages.dev/) and this repository.
- **Your setup comes with you.** The new `.deb` and `.rpm` replace the old package. The first start takes over your settings, presets and "Start at login", and closes a copy of the old app that is still running, so your sound isn't processed twice. The AppImage does the same.
- If you chose "FXSound" or "FXSound Microphone" by hand in another app, such as Discord or OBS, choose the Tonelynx one there.
- Files you export now say Tonelynx. Preset files, configuration files and share links from the old app still open.

### If you use the Snap
- Snaps can't read each other's settings, and a Snap can't change its name. In the old app, use Settings → Configuration file → Export…, and quit it. Then `sudo snap install tonelynx`, and Import… there. After that, `sudo snap remove fxsound-linux`.

## [1.7.1] - 2026-12-30

Fixes only. Your settings and presets carry over from 1.7.0.

### Fixed
- **Closing the window frees its memory again** on systems with WebKitGTK 2.54, such as Fedora 45. Every time the window was closed and opened again while Tonelynx kept running, about 135 MB stayed in use until Tonelynx quit (#547).
- **The app menu shows the app's real name.** The `.deb`, `.rpm` and AppImage listed it under its package name, in no category; it is now with the other audio apps (#546).
- **Software centres know the app.** GNOME Software didn't list an installed Tonelynx at all. It now shows its page, with the description, screenshots and release notes, and can uninstall it. The `.deb` and `.rpm` also have a package description and a link to the website, which installers show (#546).
- Volume mixers can show Tonelynx's icon: it was announced under a name that no package installs (#546).
- With processing off and no output device connected, the output list no longer says "Power on to adjust" (#545).

### For contributors
- The code is easier to find your way in: one file per job in the backend, one component per part of the window, and the packaging files in `packaging/`. `CONTRIBUTING.md` has the new layout (#544, #545).
- CI checks the menu entry, the icon and the software-centre description inside each package (#546).

### Documentation
- **Arch Linux: install from the AUR** (#539). The README, the guide and the download page now cover [`fxsound-linux-bin`](https://aur.archlinux.org/packages/fxsound-linux-bin), published and maintained by @lcaohoanq.

All changes since 1.7.0: [v1.7.0...v1.7.1](https://github.com/Raul909/Tonelynx/compare/v1.7.0...v1.7.1)

## [1.7.0] - 2026-12-30

### Added
- **A light theme.** The sun and moon switch at the top right of the controls changes between dark and light at once, spectrum included. Dark stays the default and its colours are unchanged. The choice is remembered, and a light window opens light, without a dark flash first. The title bar and the lists that the selectors open are drawn by GTK, and now follow Tonelynx's theme instead of the desktop's: with the dark theme on a light desktop, they are now dark too. The theme is part of an exported configuration; importing a file saved before there were themes keeps the one in use.
- **GPU rendering, as an option** (Settings → GPU rendering, off by default). The window is drawn on the graphics card instead of by Mesa's software rasteriser. Because the GPU path has aborted WebKitGTK at startup on some systems (1.1.x, [#516](https://github.com/Raul909/Tonelynx/issues/516)), every window built on the GPU is guarded: a marker file is written before the window starts and removed once the page has drawn a few seconds in. If the window never draws, because Tonelynx or the window's web process crashed or the window stayed frozen for 20 seconds, the next launch goes back to software and turns the option off, with a note in Settings, even if Tonelynx was quit normally in between. Quitting in the first seconds is not counted as a failure. It applies from the next launch. A `LIBGL_ALWAYS_SOFTWARE` set by the user still wins for that launch, as before; the switch still changes the saved choice. The option belongs to the computer it was set on: exporting the configuration leaves it out, and importing a file keeps this computer's choice. Contributed by @Davicjc in #521.

### Fixed
- **No more silence after Tonelynx is stopped while it is still starting.** Logging out, or a `kill`, in the first moments ended it on the spot and left the Tonelynx device behind as the default output, so nothing could be heard until Tonelynx was opened again. It now cleans up from the moment it touches the audio.

### Removed
- **The Flatpak.** Releases no longer include `fxsound-linux.flatpak`, and CI no longer builds it. Flathub doesn't accept apps named after another company's product, as this one then was. The Snap Store, `.deb`, `.rpm` and AppImage stay. If you installed the Flatpak, the guide explains how to move to another package and keep your settings.
- Eight helper scripts in `scripts/` that no longer matched the project, such as `show-guide.sh`, which listed files that don't exist.

## [1.6.0] - 2026-12-20

### Added
- **Flatpak** (#534, planned by @luuhaidn-cloud). Every release now has `fxsound-linux.flatpak` for any distro with Flatpak. To install it, run `flatpak install --user ./fxsound-linux.flatpak` and then start it with `flatpak run com.fxsound.linux`. It runs on the GNOME runtime from Flathub, works with PipeWire and PulseAudio, and has the tray icon and "Start at login". It has no network access and no access to your files: exporting and importing go through the desktop's file chooser. It isn't on Flathub yet, so it doesn't update itself; install a newer file over it. Its settings are separate from another install of Tonelynx; use Settings → Configuration file to carry them over.

### Changed
- **A clearer spectrum** (#531, by @lcaohoanq). On loud music most bars used to hit the top together; now each one has its own height, so bass notes stay apart from each other and from the rest. The bass is analysed in finer detail. A wide window shows 64 bars and a small one 32. The display adapts to the level: loud passages are scaled down at once, and quiet ones are lifted by at most 6 dB, so turning the volume down still shows smaller bars. When nothing shows the spectrum, because the window is closed or on another workspace, its analysis pauses.

### Website
- The download page has the Flatpak, with commands to install and remove it.

### Documentation
- The guide covers installing the Flatpak, where it keeps its settings and logs, and what to do if its window stays empty because the desktop's portal isn't working. `flatpak/README.md` explains how it is built, what the sandbox allows, and what Flathub would need.
- The README thanks the people whose code is in Tonelynx.

### Tests
- CI builds the Flatpak for every pull request and runs it in its sandbox on PipeWire (Ubuntu 24.04) and on PulseAudio (Ubuntu 22.04). The checks cover the Tonelynx device, routing, the interface, the tray, a second launch, starting at login and cleanup on exit.

## [1.5.2] - 2026-12-20

### Changed
- **Large landscape windows give the tabs the full width** (#532, by @lcaohoanq). In a full tile on Hyprland (Omarchy), sway or i3, or a maximized window, the spectrum used to fill half the window, which left a big empty area whenever nothing was playing. Now it sits beside the preset and output controls, the equalizer, effects and settings use the whole width below them, and Settings is laid out in two columns. This applies to windows at least 900×560 and wider than 5:4. Smaller windows (a half-height tile on a 1080p screen, say) and portrait tiles look exactly as in 1.5.1.

### Documentation
- The guide's section on tiling window managers describes the layouts a window gets at each size.

## [1.5.1] - 2026-12-17

### Fixed
- **The interface fills its window** (#529, reported by @lcaohoanq). On Hyprland (Omarchy), sway, i3 and other tiling window managers it stayed a small panel in the middle of a large tile, and in a half-height tile the status bar was cut off. Now everything scales with the window, text included: a wide window shows two columns, with the presets, output and spectrum beside the tabs, and a tall one keeps the single column. The same goes for a maximized window on any desktop. The default window looks as before, and can now be made as small as 320×240.
- A full-screen window costs no more CPU than the small panel did, although its spectrum is many times larger: only the part of each bar that changed is redrawn.

### Website
- **The microphone demo works in Chrome and Edge.** The site's own security header blocked the microphone, and the page then said you had refused it. It also says so when no microphone is plugged in, another app is using it, or it is unplugged.
- **The EQ Lab works on phones.** Swiping over the graph scrolls the page instead of throwing bands to +12 dB, and the labels and handles are large enough to read and grab.
- In the EQ Lab, Pause keeps your place, the first Play no longer changes sound after a moment, and a share link opened while the lab is already open is loaded.

### Documentation
- The guide covers tiling window managers, including the rule for a small floating window on Hyprland and sway.

### Tests
- The app now runs in sway, a tiling Wayland compositor, on every pull request, at seven tile sizes from 460×500 to 2540×1380.

## [1.5.0] - 2026-12-10

### Added
- **Microphone noise suppression.** A new Microphone tab: **Process my microphone** adds a "Tonelynx Microphone", your real microphone with the background noise taken out, and makes it the default input, so Discord, Zoom, Meet, OBS and your browser use it with no setup. Switching it off, or quitting, removes it and gives you your own microphone back; a crash is cleaned up on the next launch. It is off until you switch it on.
- **Four modes, as in voice-chat apps:** Off (only a rumble filter), Light (about 14 dB less steady noise, the room still natural), Standard (RNNoise, Xiph's speech-trained network) and **Voice isolation** (Standard plus a voice gate: silence between words, no keyboard clicks). Measured on a person reading aloud over fan noise, the pauses get 13.5, 34 and 67 dB quieter, and the voice stays within 0.2 dB of its level. About 20 ms of processing delay.
- **Auto volume** keeps your voice at an even level, adjusting only while you speak; **Hear yourself** plays the processed voice back so you can compare the modes. Live input and output meters show the noise go.
- Tonelynx follows the microphone you pick in the system settings or in the tab, as it does for outputs, and remembers it. Unplug the last one and the tab says so; the Tonelynx Microphone stays (silent), so a call keeps its input, and picks up a microphone the moment one is plugged in.
- Importing a configuration file brings the microphone's mode and auto volume along, but never switches the microphone on or off: that records you, so only you do it.
- **Try it in your browser** at [tonelynx.pages.dev/voice](https://tonelynx.pages.dev/voice/): the same microphone processing (voice.rs, built for WebAssembly) on your own voice, before installing.

### Tests
- `voice.rs` is tested on real speech (a public-domain LibriVox recording) mixed with noise: noise removed in the pauses for each mode, the voice's level and waveform kept, auto volume, the limiter, glitch-free mode changes and constant latency.
- The routing suite gains a microphone section, run against real PipeWire and PulseAudio servers: the Tonelynx Microphone appears and becomes the default, noise drops in Standard and Voice isolation on real speech, Tonelynx follows a microphone change, unplugging every microphone is reported and recovered from without busy-polling, quitting gives back the default from before Tonelynx (never one picked only in Tonelynx), and a crash's leftover is removed on the next launch, even with the microphone now switched off. It also checks the cost (no microphone thread while it is switched off; under 6% of a core while it processes a voice, in a release build), that music keeps playing through Tonelynx alongside it, and that the app logs no errors outside the two sections that break the audio server on purpose.
- Measured separately on release builds of 1.4.0 and 1.5.0 side by side: with the microphone off, 1.5.0 uses the same CPU as 1.4.0; switched on, it adds 1–4% of one core depending on the machine, under 1% of it for the noise removal itself and the rest for keeping the delay near 40 ms.

## [1.4.0] - 2026-12-10

### Added
- **Your own presets.** A "⋯" menu beside the preset selector saves the current sound under a name you choose, and it appears under "Your presets" in the selector. The same menu imports and exports a preset as a small file, copies a share link, and deletes the preset in use. Up to 100 presets are kept with your settings. Files that aren't presets, or come from a newer Tonelynx, are refused, and names that clash with a built-in preset are adjusted.
- **The EQ Lab** on the website ([tonelynx.pages.dev/eq](https://tonelynx.pages.dev/eq/)): drag a curve on the real frequency response and hear it, through the same EQ filters as the app, on a demo loop generated in the browser or on your own music, which is played locally and never uploaded. It suggests a starting point from what you listen on, what you play and what you'd like more of, and explains each change. Download the result for Tonelynx or share it as a link; a share link copied in Tonelynx opens there with the exact curve. Presets can be submitted to a community collection through a GitHub issue form.
- **Configuration file** (Settings → Configuration file): export the EQ, effects, your presets and the app's options to one file, and import them on another computer. The output device is left out, and the one in use is kept. Contributed by @Davicjc in #520.

### Changed
- The Settings tab scrolls inside itself when its rows don't fit, so the status bar stays in view (#520).
- The website's comparison now covers EasyEffects, JamesDSP, PipeWire's filter-chain and the equalizers built into players, with what each does well and its drawbacks, Tonelynx's included.
- The website deploys by itself when it changes on `main` (once that version is released), so site fixes no longer wait for an app release.

### Fixed
- The preset buttons on the website's home and features pages switch the graph again.

## [1.3.1] - 2026-12-10

### Changed
- **A calmer look.** The glows, gradients and letter-spaced capitals are gone: the power button and sliders are flat, the equalizer has fader caps instead of glowing knobs, the spectrum is drawn in one colour, and labels, tabs and the status bar read in normal sentence case in all twelve languages. Nothing moved; every control is where it was.
- **A new website**, now with separate pages: [features](https://tonelynx.pages.dev/features/) (with each preset's real frequency response, computed from the engine's own filters, and every preset's settings), [downloads](https://tonelynx.pages.dev/download/) with step-by-step commands per distro, a [comparison with EasyEffects and JamesDSP](https://tonelynx.pages.dev/compare/), [help](https://tonelynx.pages.dev/help/) and a [changelog](https://tonelynx.pages.dev/changelog/). Fonts are self-hosted, and there is a sitemap for search engines.
- **Snap Store listing:** a clearer summary and description, new screenshots, links to the website, source and issue tracker, and a second category (Utilities).
- New screenshots everywhere, and a shorter README.

### Added
- `scripts/bump-version.sh` sets the version in every file that carries it, website pages included. `scripts/verify-version.sh` now checks every page of the site for stale download links.

## [1.3.0] - 2026-12-02

### Fixed
- **Tonelynx no longer drains the battery while its window is open or minimized ([#518](https://github.com/Raul909/Tonelynx/issues/518)).** The visualizer ran an animation loop and polled the engine 20 times a second for as long as the window existed: in silence, while bypassed, and minimized. On a Ryzen laptop that kept `WebKitWebProcess` at ~205 ms/s and the machine at 18–22 W instead of 5–6 W. The visualizer now:
  - stops drawing once the bars settle in silence or bypass, and only checks a few times a second for sound to return;
  - stops completely while the window is hidden;
  - pauses when the window is minimized or covered, **including on Wayland**, where an app is never told it was minimized. The compositor stops letting GTK paint a hidden window, so the backend counts the window's paints, and the visualizer pauses when its frames stop reaching the screen. It resumes as soon as the window gets focus or is painted again;
  - draws at 15 fps instead of 30 while another window has focus;
  - no longer asks WebKit for every display frame only to skip half of them, which made WebKit run a full rendering update 60 times a second.

  Measured on release builds in our Linux test container, where 1.2.1 → 1.3.0 gives:
  - web view with the window open in silence: 45 → 6 ms/s of CPU, and 240 → 31 wake-ups/s;
  - window off screen on Wayland with music playing: 119 → 7.5 ms/s;
  - window open but unfocused: 128 → 71 ms/s;
  - window closed into the background: no web process at all, only the 27 ms/s audio engine.

### Added
- **Run in the background.** Closing the window leaves your sound enhanced. A tray icon reopens the window, switches processing on and off, or quits. The window is destroyed rather than hidden, which ends its WebKit process and all of its work and memory; opening Tonelynx again from the tray or the app menu builds a fresh window. This is on by default where the desktop shows tray icons (Ubuntu, KDE, Cinnamon, XFCE, MATE, Budgie…). On plain GNOME, where there is no tray, closing still quits unless you turn the option on, so Tonelynx never ends up running with no way back.
- **Start at login**, in the background without the window: a standard autostart entry running `fxsound-linux --background`. In the Snap, snapd starts it from the snap's own autostart folder, since a confined app cannot write `~/.config/autostart`. An AppImage entry moves to the newest AppImage you start.
- **A Settings tab**: language, the visualizer (it can be turned off), keep running when closed, start at login, and a Quit button.
- **Twelve languages**: English (the default), Deutsch, Español, Français, Italiano, Polski, Português (Brasil), Türkçe, Русский, Українська, 日本語 and 简体中文, chosen in Settings and applied at once to the window and the tray menu. Corrections from native speakers are welcome in `src/i18n.js`.
- `--background` command-line flag: start without opening the window.
- Thanks to @Davicjc, whose [#515](https://github.com/Raul909/Tonelynx/pull/515) first proposed a tray icon, close-to-tray, autostart, a visualizer that pauses, a Settings tab and translations.

### Changed
- The tray library (libayatana-appindicator3) is loaded only if present, and is a recommended rather than required dependency of the .deb and .rpm. Tauri aborts the whole app when the library is missing, so Tonelynx checks for it first and simply runs without a tray icon.
- The visualizer reads the spectrum without locking the audio engine, which the audio thread holds while it processes each block.
- New screenshots, including the Settings tab, and a rebuilt website with install instructions per distro, a comparison with EasyEffects and a FAQ.

### Tests
- The routing suite (`tests/audio-routing/verify.sh`) checks, on PipeWire and on PulseAudio:
  - that the web view goes idle in silence;
  - that closing the window still quits without a tray;
  - that with background mode on, closing keeps the sound processed, ends the web process, and that opening Tonelynx again brings the window back;
  - that `--background` starts without a window.
  It now runs 71 checks.
- The Snap smoke test checks that the tray library loads under confinement.


## [1.2.1] - 2026-11-30

### Fixed
- **The AppImage shows its window again on Arch, Manjaro, CachyOS and other distros with a current Mesa ([#516](https://github.com/Raul909/Tonelynx/issues/516)).** The window stayed blank and the terminal ended with `Could not create default EGL display: EGL_BAD_PARAMETER. Aborting...`, while audio was still routed. The AppImage is built on Ubuntu 22.04 and bundled that release's libwayland, but never Mesa, so the system's newer Mesa got loaded next to the old libwayland, and WebKit could not create its EGL display. None of the `WEBKIT_*` or `LIBGL_ALWAYS_SOFTWARE` workarounds helped, because the failure is in which libraries get loaded. The AppImage now uses the system's libwayland (`scripts/appimage-use-host-wayland.sh`, run by the release build). On current Arch (Mesa 26.3, PipeWire 1.6) it renders and passes every routing test, and CI now checks this on every pull request.
- **The Snap explains itself on Ubuntu 22.04 and other systems running Ubuntu's PulseAudio.** That PulseAudio has a snap policy that lets only classic snaps load modules, and no snap permission grants it, so the snap can never add the Tonelynx device there. It used to retry forever with "The audio server won't create the Tonelynx device"; it now says that PulseAudio doesn't allow this in a snap, and the window points to the AppImage, `.deb` and `.rpm`, which work there. The system's audio is left untouched. The snap works wherever the audio server is PipeWire (Ubuntu 22.10 and newer, Fedora, Mint 22…).
- **Quitting right after changing a setting could lose all your settings.** On exit Tonelynx wrote the settings file at the same moment as its delayed background save. The two could leave an unreadable file, which was then ignored at the next launch, so everything reset to defaults. The exit save now waits for the background one.
- **Far less CPU while the window is open.** The power button and the status light pulsed forever, and since WebKitGTK draws in software here (see `lib.rs`), every frame of that pulse was repainted and re-blurred on the CPU. That cost about 30% of a core for the web view, even in silence; #516 measured 46%. Both now glow steadily. The visualizer also draws at 30 fps instead of 60, since its data changes 20 times a second. In testing, the web view now uses about 4% of a core, with or without music.

### Changed
- **New app icon** for the menu, the dock, the Snap Store and the website, replacing Tauri's placeholder logo. Its source is `src-tauri/icons/icon.svg`; `scripts/make-icons.sh` regenerates every size.
- **New screenshots, taken from the running app** on a real PipeWire session (`tests/audio-routing/screenshots.sh`), replacing pre-1.1.4 images that showed a device list the app no longer fakes. The README, `GUIDE.md`, website and Snap Store description were rewritten. They stated that an AUR package existed (it doesn't) and that the snap works everywhere (it needs PipeWire).
- The Snap now has a proper title, licence, links and icon in the store.
- Images in `public/` were being built into the app; they're gone, which makes the app smaller.

### Tests
- The end-to-end routing suite now also checks that the system volume and mute still work through Tonelynx, that the power button in the real window bypasses and restores processing, and that music already playing when Tonelynx starts moves into it and back out at exit. It runs on Ubuntu 22.04's PulseAudio 15.99 too.
- New CI jobs run the release AppImage on current Arch Linux and the Snap on Ubuntu 22.04's PulseAudio.
- The Docker test harness works with current Ubuntu 24.04 packages again: WirePlumber 0.4.17-1ubuntu4.1 quits without logind, so the tests switch its Bluetooth monitor off.


## [1.2.0] - 2026-10-04

### Fixed
- **The window no longer freezes a few seconds after launch ([#510](https://github.com/Raul909/Tonelynx/issues/510)).** Listing the output devices waited on the audio server from the UI thread, for a signal that never came, so every launch hung until the desktop offered to force-quit it — the `Killed` / exit code 137 in #511. The UI no longer talks to the audio server at all, every wait on the server has a time limit, and a stopped or restarting server now shows "Waiting for the audio server…" instead of freezing the window.
- **No more doubled audio or feedback loop ([#511](https://github.com/Raul909/Tonelynx/issues/511)).** Tonelynx recorded what the speakers were playing and played its processed copy into the same speakers: you heard the original and the processed version on top of each other, and Tonelynx re-recorded its own output, so the sound echoed every couple of seconds and grew louder each time. Tonelynx now adds its own **Tonelynx** output device and makes it the default; applications play into it and Tonelynx plays the result on your real speakers or headphones — exactly once.
- **The Snap no longer aborts at launch** with `libEGL fatal: did not find extension DRI_Mesa version 1` (#511). It bundled its own Mesa 23.2 next to the GNOME runtime's Mesa 25.2, and the two clashed; it now uses the runtime's libraries only, which also makes it far smaller. It now also shows up in the applications menu — it shipped without a menu entry or icon.
- **No more clicks when moving the EQ sliders or switching presets.** Every slider step rebuilt that band's filter from scratch, restarting it from silence mid-waveform — an audible click on each step of a drag, worst in the bass. Filters now keep their state and glide to new settings over 20 ms, and the power button crossfades instead of cutting.
- **Quiet passages and fade-outs are no longer muted.** The "silence" gate cut in below −60 dBFS, which is quiet music rather than silence, and chopped the Ambiance reverb tail the moment a track ended. Only true digital silence pauses processing now, and only after the tails have rung out.
- **Power off is now a true bypass**: audio keeps playing, unprocessed. It used to output silence, which only made sense while the original audio was also playing directly — the doubling above.
- The visualizer only updated when audio arrived in large blocks; it now works however the audio server delivers it.
- The `.deb` and `.rpm` now declare their dependency on libpulse, without which the app could not start on a minimal install. The unused tray-icon dependency (libayatana-appindicator) is gone.

### Added
- **Settings are remembered.** EQ, effects, preset, power state and output device are restored at launch; every launch used to start over on the Music preset.
- **The output device follows your system.** Pick a device in your sound settings or plug in headphones and Tonelynx plays there; unplug it and Tonelynx falls back to another device, then returns when it is plugged back in. The device list updates live.
- Launching Tonelynx while it is already running brings the open window to the front instead of starting a competing copy.
- Tonelynx restores your audio exactly as it was when it quits — including on logout, `Ctrl+C` or `kill` (SIGTERM/SIGINT/SIGHUP). If it was killed outright, launching it again cleans up, as does the new `scripts/reset-audio.sh`.
- The status bar says when audio is unavailable and why.
- Logs are written to `~/.local/share/com.fxsound.linux/logs/`, so bug reports can include them.
- Continuous integration on every pull request: lint, unit tests, end-to-end routing tests against real PipeWire and PulseAudio servers (`tests/audio-routing/`), and a Snap that is built, installed and launched under strict confinement.

### Changed
- `scripts/setup-audio.sh` is replaced by `scripts/reset-audio.sh`. The old script wired a loopback into a sink of the same name, which combined with the app fed audio back into itself.

### Known limitations
- If Tonelynx is killed outright (`kill -9`, a crash), its device stays the default output and you hear nothing until Tonelynx is started again or you choose your speakers in the sound settings (or run `scripts/reset-audio.sh`).
- On native PulseAudio (not PipeWire) the Tonelynx device and the sound card run on separate clocks. Tonelynx keeps the delay in check by skipping ahead if its output queue grows, which can rarely be heard as a tiny skip; under PipeWire both run on one clock and this does not happen.

## [1.1.4] - 2026-08-17

### Fixed
- **Startup no longer lies about what you are hearing.** The window opened on the Music preset while the audio engine was still flat with every effect at zero, so the sliders described a curve that was never applied until you touched a control. The engine is now seeded with the startup preset.
- **HyperBass actually boosts bass.** It applied a flat broadband gain — a volume knob that changed no tonal balance at all. It is now a low-shelf filter at 110 Hz (measured +5.4 dB at 60 Hz, ±0 dB at 8 kHz at full setting).
- **Dynamic Boost no longer makes audio quieter and grittier.** It was an instantaneous hard-knee waveshaper with no envelope and no makeup gain, so raising it attenuated the signal and added harmonic distortion. It is now a proper compressor with attack/release and makeup gain (+2.7 dB at full setting).
- **Removed pumping on loud material.** The "limiter" normalised each 1024-sample block by that block's own peak, stepping the gain at every block boundary — roughly 90 Hz amplitude modulation on anything driven past 0 dBFS. Replaced with a sample-accurate limiter whose envelope persists across buffers.
- **Fidelity now enhances treble instead of colouring bass.** It saturated the full-band signal; it now drives only the band above 3 kHz (measured ±0 dB at 80 Hz, +5.3 dB at 9 kHz).
- **The Output Device dropdown works.** Selecting a device only changed a React value — playback always went to the system default. It now retargets the live playback stream, lists real sink names, and preselects the sink audio is actually on.
- **The visualizer shows real audio.** It only used the engine's spectrum if audio happened to already be playing loudly at launch; otherwise it requested a screen-capture stream and, failing that, animated an invented sine wave. It now always reads the engine.
- **The visualizer no longer freezes.** Bars latched at their last height when playback stopped or power was switched off; they now fall to the floor.
- Fixed the spectrum smearing across neighbouring bars (an FFT window function is now applied).
- Fixed blurry visualizer rendering on HiDPI and fractionally-scaled desktops.
- Fixed the visualizer crashing on WebKitGTK older than 2.40, which lacks `Canvas.roundRect`.
- Fixed the panel being squeezed 40 px narrower than designed, and the window not fitting on 1366×768 screens. The window is now resizable with sensible minimums.
- Removed the fabricated fallback device list ("Built-in Speakers", "Headphones (3.5mm)"…) shown when detection failed.
- Fixed effect slider labels highlighting while dragging.
- Fixed the visualizer's glow overlay painting on top of the bars instead of behind them.

### Changed
- **No webfont is fetched at launch.** The UI pulled Inter from `fonts.googleapis.com` on every start, which fails under strict snap confinement and offline, delayed first paint while it timed out, and phoned home from a local-only tool. Fonts now resolve locally, and the content security policy no longer allows external hosts.
- Reduced-motion preferences from the desktop are now honoured.
- Denormal protection added to the reverb and EQ feedback paths, avoiding CPU spikes as tails decay on x86.
- The version in the status bar is injected from `package.json` at build time — it had drifted a release behind.

## [1.1.3] - 2026-07-14

### Fixed
- Fixed the app still aborting with `Could not create default EGL display: EGL_BAD_PARAMETER` on systems with no usable GPU acceleration — most visibly the AppImage on a VirtualBox/VMware VM, which stayed on a blank window while the installed `.deb` worked on the same machine. Root cause: WebKitGTK brings up a *shared EGL display at process startup regardless of compositing mode*, so the 1.1.1 (DMABUF) and 1.1.2 (compositing) toggles never prevented that abort. The app now defaults `LIBGL_ALWAYS_SOFTWARE=1`, pointing Mesa at its software rasteriser (llvmpipe) so WebKitGTK's EGL display always initializes. Set `LIBGL_ALWAYS_SOFTWARE=0` before launching to force the GPU path back on.

## [1.1.2] - 2026-07-12

### Fixed
- Fixed the app still failing on newer Mesa/Wayland systems (e.g. Fedora + GNOME) despite the 1.1.1 fix — the AppImage still aborted with `Could not create default EGL display: EGL_BAD_PARAMETER` (blank window) and the `.deb`/`.rpm` builds painted once then went **Not Responding**. WebKitGTK accelerated compositing is now disabled by default (`WEBKIT_DISABLE_COMPOSITING_MODE=1`), so the webview renders in software and never creates an EGL display. Disabling only the DMABUF renderer (1.1.1) was not enough. Set `WEBKIT_DISABLE_COMPOSITING_MODE=0` before launching to re-enable GPU compositing.

## [1.1.1] - 2026-07-12

### Fixed
- Fixed a black, unresponsive window on some Linux systems (Fedora, NVIDIA drivers, certain Mesa/Wayland and virtual-machine setups) where the app aborted with `Could not create default EGL display: EGL_BAD_PARAMETER`. The WebKitGTK DMABUF renderer is now disabled by default, which falls back to a compatible rendering path. Set `WEBKIT_DISABLE_DMABUF_RENDERER=0` before launching to opt back in.

## [1.1.0] - 2026-07-09

### Added
- **Ambiance** effect: a compact stereo reverb (reduced Freeverb — 4 comb + 2 allpass filters per channel) mixed as a parallel wet send, adding a sense of space without hollowing out the dry signal.
- **3D Surround** effect: mid/side stereo widening that preserves the mono (center) component, so mono content and downmix compatibility stay intact.

### Fixed
- The Ambiance and 3D Surround sliders previously had no effect on audio — both are now fully implemented in the Rust audio engine.

### Changed
- `apply_effects` now runs a defined chain: per-sample shaping (fidelity, dynamic, bass) → 3D surround → ambiance reverb, ahead of the limiter.

## [1.0.3] - 2026-06-24

### Fixed
- Fixed visualizer audio synchronization by mixing interleaved stereo output to mono.
- Replaced linear bin indexing with logarithmic/exponential mapping covering the full 20Hz-20kHz audible spectrum.
- Re-aligned visualizer bars responsiveness for a smoother, beat-accurate representation.

### Changed
- Increased Web Audio fallback visualizer `fftSize` to `1024` for higher resolution and identical exponential bar mapping in browser view.
- Captured updated screenshots for Equalizer and Effects tabs representing the authentic theme.

## [1.0.2] - 2026-06-24

### Added
- A dark theme with true black.
- Filled EQ region visual feedback showing boost/cut curve.
- Red visualizer gradient bars with reflections and baseline.

### Fixed
- Fixed duplicate keydown handlers, Home/End key assignments, and CSP font-blocking issues.

## [1.0.0] - 2026-03-04

### Added
- Real-time PulseAudio audio processing
- 10-band parametric equalizer (32Hz, 64Hz, 125Hz, 250Hz, 500Hz, 1kHz, 2kHz, 4kHz, 8kHz, 16kHz)
- Fidelity effect (high-frequency enhancement)
- Dynamic Boost effect (compression/limiting)
- HyperBass effect (low-frequency boost)
- Real-time FFT visualizer with 32 frequency bins
- Power toggle with bypass mode
- 10 built-in presets (Music, Movies, Gaming, Podcast, Bass Boost, Vocal Boost, Deep Bass, Treble Boost, Night Mode, Flat)
- Native Linux application using Tauri 2.0
- Rust audio engine with libpulse bindings
- AppImage distribution (universal)
- Deb package (Ubuntu/Debian)
- RPM package (Fedora/RHEL)
- System tray icon support
- Comprehensive documentation

### Changed
- Migrated from web-only UI to native Tauri application
- Replaced fake visualizer with real FFT analysis
- Updated UI to show v1.0.0

### Technical
- Tauri 2.0 framework
- Rust backend with PulseAudio integration
- React 18 frontend
- RustFFT for spectrum analysis
- ~20-30ms audio latency
- ~30-50MB memory usage
- ~8-15% CPU usage during processing

## [0.1.0] - 2026-03-03

### Added
- Initial Tauri project structure
- Basic audio engine skeleton
- Tauri command handlers (set_eq_band, set_effect, set_power)
- React UI with Tauri IPC integration

### Changed
- Migrated from pure web app to Tauri

## [0.0.0] - 2026-03-03

### Added
- Initial web-only UI mockup
- 10-band EQ interface
- 5 effect sliders
- Preset selector
- Fake animated visualizer
- Tonelynx-inspired dark theme

### Note
- No actual audio processing in this version
- UI demonstration only

---

## Upcoming

### [1.2.0] - Planned
- Virtual-sink capture architecture (eliminate audio doubling/feedback for true system-wide processing)
- Advanced HRTF-based 3D Surround
- Per-application audio routing
- Device selection from PulseAudio

### [2.0.0] - Future
- PipeWire native support
- Plugin system for custom effects
- Custom effect chains
- Advanced visualizer modes
- Remote control API

---

[1.1.3]: https://github.com/Raul909/Tonelynx/releases/tag/v1.1.3
[1.1.2]: https://github.com/Raul909/Tonelynx/releases/tag/v1.1.2
[1.1.1]: https://github.com/Raul909/Tonelynx/releases/tag/v1.1.1
[1.1.0]: https://github.com/Raul909/Tonelynx/releases/tag/v1.1.0
[1.0.3]: https://github.com/Raul909/Tonelynx/releases/tag/v1.0.3
[1.0.2]: https://github.com/Raul909/Tonelynx/releases/tag/v1.0.2
[1.0.0]: https://github.com/Raul909/Tonelynx/releases/tag/v1.0.0
