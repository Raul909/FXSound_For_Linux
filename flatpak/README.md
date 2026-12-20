# Flatpak

`io.github.Raul909.FXSound_For_Linux.yml` packages FXSound as a Flatpak
(#534) for the GitHub Release bundle and FXSound's own Flatpak repository.
It isn't the Flathub manifest (see [Flathub](#flathub)). It doesn't compile
the app. It takes the `.deb` that the release build makes and puts its
binary, icons and menu entry on the GNOME runtime, which provides WebKitGTK
4.1, GTK 3 and libpulse. This is the approach in
[Tauri's Flatpak guide](https://v2.tauri.app/distribute/flatpak/). The only
thing compiled is the tray library, libayatana-appindicator, which the
runtime lacks.

The app ID is `io.github.Raul909.FXSound_For_Linux`. 1.6.0's bundle used
`com.fxsound.linux`, which Flathub doesn't allow; the metainfo lists it in
`<replaces>`.

## The FXSound repository

Every release is published to a signed Flatpak repository on GitHub Pages,
so installs update with the user's other Flatpaks:

```bash
flatpak install --user https://raul909.github.io/FXSound_For_Linux/fxsound-linux.flatpakref
```

That adds the repository as `fxsound-linux` and installs FXSound; the
GNOME runtime comes from Flathub. `fxsound-linux.flatpakrepo` adds the
repository only. The bundle on the GitHub Release (`fxsound-linux.flatpak`)
carries the repository's address and key too, so installing the file also
sets up updates.

`build-repo.sh` builds all of it from a `.deb`: the repository, signed, with
AppStream data and static deltas; the `.flatpakref`, `.flatpakrepo` and
public key; a short `index.html`; and the bundle.

- **Every pull request and push to main**: CI's `flatpak` job runs it with a
  throwaway key for `http://127.0.0.1:8123`, then adds a second commit.
  `flatpak-test` serves that, installs the bundle and runs it on PipeWire
  (Ubuntu 24.04) and PulseAudio (Ubuntu 22.04, Flatpak 1.12). It then
  updates the install from the repository, and installs it again from the
  `.flatpakref`. The `flatpak` artifact on the run's summary page has the
  bundle and the repository.
- **Every release**: `release.yml` calls `flatpak-repo.yml`, which runs it
  with the project's key on the release's `.deb`, deploys the repository to
  GitHub Pages and attaches the bundle to the GitHub Release. The name has
  no version, so `releases/latest/download/fxsound-linux.flatpak` always
  points at the newest. To publish a release again, run "Flatpak
  repository" from the Actions tab with its tag.

Each release replaces the repository with one that holds only that release.
Flatpak only needs the newest commit to update, so nothing is lost.

### The signing key

Installed copies check every update against the key they were installed
with, so the key must stay the same for every release. If it's lost or
changed, everyone has to install FXSound again. Make it once, with no
passphrase (GitHub Actions can't type one):

```bash
export GNUPGHOME="$(mktemp -d)"
gpg --batch --passphrase '' --quick-gen-key 'FXSound for Linux Flatpak' rsa4096 sign never
gpg --armor --export-secret-keys > fxsound-flatpak-key.asc
gh secret set FLATPAK_GPG_KEY < fxsound-flatpak-key.asc
```

Keep `fxsound-flatpak-key.asc` somewhere safe and private, such as a
password manager. Then delete the temporary folder.

GitHub Pages must be on for the repository, with "GitHub Actions" as its
source, and the `github-pages` environment must allow `v*` tags to deploy,
because releases run from a tag.

## Build it yourself

You need an x86_64 Linux machine with `flatpak` and `flatpak-builder`.
Flatpak doesn't exist on macOS or Windows, so these commands fail there; on a
Mac, use a Linux virtual machine, or download the `flatpak` artifact from a CI
run.

```bash
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
npm ci && npm run tauri:build
cp src-tauri/target/release/bundle/deb/*.deb flatpak/fxsound-linux.deb
flatpak-builder --user --install --force-clean --install-deps-from=flathub \
    build-flatpak flatpak/io.github.Raul909.FXSound_For_Linux.yml
flatpak run io.github.Raul909.FXSound_For_Linux
```

`tests/flatpak-smoke.sh` is the test CI runs. It changes the user session
(lingering, its own audio devices), so it runs in CI only.

## What the sandbox allows

| Permission | Why |
|---|---|
| `--socket=wayland`, `--socket=fallback-x11`, `--share=ipc`, `--device=dri` | The window |
| `--socket=pulseaudio` | Adding the FXSound device and microphone, and playing to the real output. PipeWire serves this too. |
| `--talk-name=org.kde.StatusNotifierWatcher` | The tray icon |
| `--filesystem=xdg-config/autostart:create` | "Start at login" on desktops without the Background portal |

There's no network access, because FXSound never goes online. File dialogs
(exporting and importing the configuration) use the desktop's file chooser
portal, so the app needs no access to your files.

## How the app behaves differently in the sandbox

`src-tauri/src/flatpak.rs` holds the code for this. It only applies when
`FLATPAK_ID` is set.

- Each run gets a private `$XDG_RUNTIME_DIR`. The single-instance socket and
  the tray icon's image files go in `$XDG_RUNTIME_DIR/app/$FLATPAK_ID`
  instead. Every run shares that folder and the desktop's panel can read it.
- "Start at login" asks the desktop's Background portal (`portal.rs`), which
  writes `~/.config/autostart/io.github.Raul909.FXSound_For_Linux.desktop`
  for the app. GNOME and KDE have the portal. Elsewhere (sway, Hyprland,
  Xfce, Cinnamon and others) FXSound writes its own
  `~/.config/autostart/fxsound-linux.desktop`, if the sandbox can reach that
  folder, with
  `flatpak run --command=fxsound-linux io.github.Raul909.FXSound_For_Linux --background`.
  A Flatpak without the autostart permission explains instead that the
  desktop can't start it at login, and gives that command.
- It tells the audio server it manages audio (`media.category = Manager`
  on its PulseAudio connections), as mixers and patchbays do. Under
  PipeWire, WirePlumber gives a Flatpak's audio clients read-only access
  otherwise. FXSound could then add its device, but PipeWire would refuse
  to make it the default output, so nothing would be processed. PulseAudio
  ignores the property.
- Settings live in
  `~/.var/app/io.github.Raul909.FXSound_For_Linux/config/com.fxsound.linux/`
  and logs in
  `~/.var/app/io.github.Raul909.FXSound_For_Linux/data/com.fxsound.linux/logs/`.
  (`com.fxsound.linux` there is Tauri's identifier, which every package
  shares and which didn't change.) They are separate from a `.deb`, `.rpm`
  or AppImage install. To carry settings over, use Settings → Configuration
  file → Export… in the old install and Import… in the Flatpak.

## Moving from 1.6.0's bundle

1.6.0's bundle installed `com.fxsound.linux`, with no way to update.
Flatpak can't move its settings to the new ID by itself. Before running the
new one:

```bash
flatpak uninstall --user com.fxsound.linux       # keeps its settings
mv ~/.var/app/com.fxsound.linux ~/.var/app/io.github.Raul909.FXSound_For_Linux
rm -f ~/.config/autostart/fxsound-linux.desktop  # if "Start at login" was on
flatpak install --user https://raul909.github.io/FXSound_For_Linux/fxsound-linux.flatpakref
```

Then switch "Start at login" on again if it was on.

## Updating the pieces

- **Runtime**: GNOME 51 is the last GNOME runtime with WebKitGTK 4.1 for
  GTK 3. GNOME 52 removed it, and GNOME 51 is supported until about
  September 2027. The way forward is Tauri moving to GTK 4 and WebKitGTK 6.0.
  Until then, keep `runtime-version: '51'` and the CI image tag
  `gnome-51` in step.
- **Tray library**: `shared-modules/` is a copy of
  [flathub/shared-modules](https://github.com/flathub/shared-modules) at
  commit `34add58f5362`. It holds only `libayatana-appindicator` and
  `intltool`, which it needs. Refresh it from there. A Flathub manifest
  would use that repository as a git submodule.

## Flathub

FXSound is **not on Flathub**. The bundle on GitHub Releases and the
FXSound repository are separate from Flathub, so `flathub.org` doesn't list
them. An earlier submission, flathub/flathub#7996, was closed without a
review. These are Flathub's rules that matter for this app, from its
[requirements](https://docs.flathub.org/docs/for-app-authors/requirements)
and [submission](https://docs.flathub.org/docs/for-app-authors/submission)
pages:

1. **No AI-written packaging.** Under Flathub's Generative AI policy, a
   Flathub manifest must not contain AI-generated or AI-assisted content,
   and disclosing it doesn't exempt it. AI tools must not open the submission
   pull request or write its description, commit messages, comments or
   replies. AI-generated code in the app itself must be disclosed. The
   manifest in this folder was written with AI help, so it can't be the
   Flathub manifest: a person has to write that one, and the pull request.
2. **Built entirely from source.** Every open-source submission must be built
   from source, and so must any dependency the manifest includes. Prebuilt
   binaries aren't allowed in the pull request, and exceptions are only for
   well-known vendors. Repackaging the `.deb`, as this manifest does, won't
   be accepted. Flathub builds have no network, so the Cargo crates and npm
   packages have to be listed as sources, which
   [flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools)
   generates (`flatpak-cargo-generator` for `src-tauri/Cargo.lock`,
   `flatpak-node-generator` for `package-lock.json`).
3. **An ID the project controls.** `com.fxsound.linux` was refused twice
   over: IDs may not end in `.linux`, and a `com.fxsound` ID claims
   fxsound.com. A GitHub project uses `io.github.<user>.<repo>` with at least
   4 parts, and the last part must be the repository's name. FXSound's ID is
   now `io.github.Raul909.FXSound_For_Linux`; the metainfo and menu entry at
   the top of the repository carry it.
4. **A name that doesn't claim to be official.** An app may not use a
   vendor's name, or icon, in a way that implies it is part of that
   vendor's project. "FXSound" is FxSound's product name, so reviewers may
   ask for a different name.
5. **Portals instead of static permissions.** Where a portal covers what the
   app needs, the portal is required. "Start at login" goes through the
   Background portal, so a Flathub manifest doesn't need
   `--filesystem=xdg-config/autostart`. Every permission has to be explained
   in the pull request.
6. **The process.** Fork flathub/flathub with all branches, branch from
   `new-pr`, and open the pull request against `new-pr` (not `master`),
   keeping the template. The manifest goes at the top, named after the app
   ID. Before submitting, build it with
   `flatpak run --command=flathub-build org.flatpak.Builder --install <manifest>`
   and check it with
   `flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest <manifest>`.
   Reviewers start a test build when you comment `bot, build`.
