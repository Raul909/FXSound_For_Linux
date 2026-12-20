# Flatpak

`com.fxsound.linux.yml` packages FXSound as a Flatpak (#534). It doesn't
compile the app. It takes the `.deb` that the release build makes and puts
its binary, icons and menu entry on the GNOME runtime, which provides
WebKitGTK 4.1, GTK 3 and libpulse. This is the approach in
[Tauri's Flatpak guide](https://v2.tauri.app/distribute/flatpak/). The only
thing compiled is the tray library, libayatana-appindicator, which the
runtime lacks.

## Where the bundle comes from

- **Every pull request and push to main**: CI's `flatpak` job builds
  `fxsound-linux.flatpak`, and `flatpak-test` installs it and runs it on
  PipeWire (Ubuntu 24.04) and PulseAudio (Ubuntu 22.04, Flatpak 1.12). The
  bundle is the `flatpak` artifact on the run's summary page; artifacts are
  kept for 90 days.
- **Every release**: the `flatpak` job in `release.yml` builds it from the
  release's `.deb` and attaches it to the GitHub Release as
  `fxsound-linux.flatpak`. The name has no version, so
  `releases/latest/download/fxsound-linux.flatpak` always points at the newest.

## Build it yourself

You need an x86_64 Linux machine with `flatpak` and `flatpak-builder`.

```bash
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
npm ci && npm run tauri:build
cp src-tauri/target/release/bundle/deb/*.deb flatpak/fxsound-linux.deb
flatpak-builder --user --install --force-clean --install-deps-from=flathub \
    build-flatpak flatpak/com.fxsound.linux.yml
flatpak run com.fxsound.linux
```

To make a bundle file you can share, build into a repository and export
it:

```bash
flatpak-builder --user --force-clean --install-deps-from=flathub --repo=repo \
    --default-branch=stable build-flatpak flatpak/com.fxsound.linux.yml
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    repo fxsound-linux.flatpak com.fxsound.linux stable
```

`tests/flatpak-smoke.sh` is the test CI runs. It changes the user session
(lingering, its own audio devices), so it runs in CI only.

## What the sandbox allows

| Permission | Why |
|---|---|
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` | The window |
| `--socket=pulseaudio` | Adding the FXSound device and microphone, and playing to the real output. PipeWire serves this too. |
| `--talk-name=org.kde.StatusNotifierWatcher` | The tray icon |
| `--filesystem=xdg-config/autostart:create` | "Start at login" writes `~/.config/autostart/fxsound-linux.desktop` |

There's no network access, because FXSound never goes online. File dialogs
(exporting and importing the configuration) use the desktop's file chooser
portal, so the app needs no access to your files.

## How the app behaves differently in the sandbox

`src-tauri/src/flatpak.rs` holds the code for this. It only applies when
`FLATPAK_ID` is set.

- Each run gets a private `$XDG_RUNTIME_DIR`. The single-instance socket and
  the tray icon's image files go in `$XDG_RUNTIME_DIR/app/com.fxsound.linux`
  instead. Every run shares that folder and the desktop's panel can read it.
- "Start at login" writes the real `~/.config/autostart` (or
  `$HOST_XDG_CONFIG_HOME/autostart`), not the sandbox's config folder, which
  the session never reads. The entry starts the app with
  `flatpak run --command=fxsound-linux com.fxsound.linux --background`.
- It tells the audio server it manages audio (`media.category = Manager`
  on its PulseAudio connections), as mixers and patchbays do. Under
  PipeWire, WirePlumber gives a Flatpak's audio clients read-only access
  otherwise. FXSound could then add its device, but PipeWire would refuse
  to make it the default output, so nothing would be processed. PulseAudio
  ignores the property.
- Settings live in `~/.var/app/com.fxsound.linux/config/com.fxsound.linux/`
  and logs in `~/.var/app/com.fxsound.linux/data/com.fxsound.linux/logs/`.
  They are separate from a `.deb`, `.rpm` or AppImage install. To carry
  settings over, use Settings → Configuration file → Export… in the old
  install and Import… in the Flatpak.

## Updating the pieces

- **Runtime**: GNOME 51 is the last GNOME runtime with WebKitGTK 4.1 for
  GTK 3. GNOME 52 removed it, and GNOME 51 is supported until about
  September 2027. The way forward is Tauri moving to GTK 4 and WebKitGTK 6.0.
  Until then, keep `runtime-version: '51'` and the CI image tag
  `gnome-51` in step.
- **Tray library**: `shared-modules/` is a copy of
  [flathub/shared-modules](https://github.com/flathub/shared-modules) at
  commit `34add58f5362`. It holds only `libayatana-appindicator` and
  `intltool`, which it needs. Refresh it from there. Flathub itself would
  use that repository as a git submodule.

## Flathub

Flathub is a separate step. It would need:

1. **An app ID on a domain the project controls.** `com.fxsound.linux`
   implies ownership of fxsound.com, which this project doesn't have, and
   Flathub checks. `io.github.Raul909.FXSoundForLinux` is the usual
   choice for a GitHub project. Changing the ID also changes the metainfo
   file's name and `<id>`, the menu entry and the icon names, and needs a
   `<replaces>` entry in the metainfo for users of this bundle.
2. **A submission pull request** to
   [flathub/flathub](https://github.com/flathub/flathub) with the manifest.
   Flathub accepts a prebuilt binary taken from a release (an `extra-data` or
   `file` source with a sha256) for open-source apps when building from
   source is impractical. Building from source is preferred: that means
   generating `cargo-sources.json` and `node-sources.json` with
   [flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools),
   because Flathub builds have no network.
3. **A review of the permissions above.** `xdg-config/autostart` may be
   questioned. Flathub prefers the Background portal
   (`org.freedesktop.portal.Background.RequestBackground` with `autostart`),
   which the app would then use instead of writing the file.
