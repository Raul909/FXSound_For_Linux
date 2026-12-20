# Scripts

Run them from anywhere; each one changes to the repository root itself.
Setting up a development machine is in [CONTRIBUTING.md](../CONTRIBUTING.md#development-setup).

## For users

| Script | What it does |
|---|---|
| `reset-audio.sh [output-device]` | Removes a leftover "FXSound" output device and restores your usual default output. Only needed after FXSound was killed or crashed; starting FXSound again cleans up too. |

## Releasing

| Script | What it does |
|---|---|
| `bump-version.sh 1.8.0` | Writes a new version everywhere it appears, then runs `verify-version.sh`. The CHANGELOG entry and the metainfo `<release>` are written by hand. |
| `verify-version.sh` | Fails if any file disagrees with `package.json`'s version. CI runs it on every pull request. |
| `snap-store-listing.py` | Sends the Snap Store listing (description, screenshots, banner) to the store. Run by the `snap-store-listing` workflow. |

## Assets

| Script | What it does |
|---|---|
| `make-icons.sh` | Regenerates every icon from `src-tauri/icons/icon.svg`. |
| `compose-screenshots.py <dir>` | Builds the README, store and social images from captures made by `tests/audio-routing/screenshots.sh`. |
| `build-web-engine.sh` | Builds `audio.rs` for WebAssembly, for the website's EQ Lab. |

## Packaging and the website

| Script | What it does |
|---|---|
| `appimage-use-host-wayland.sh` | Makes the AppImage use the system's libwayland (#516). CI runs it on every AppImage. |
| `cf-setup.mjs` | One-time Cloudflare Pages setup for the website (`npm run cf:setup`). |

The Flatpak's build script is [`flatpak/build-repo.sh`](../flatpak/build-repo.sh).
