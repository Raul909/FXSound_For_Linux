# Contributing to Tonelynx

Thanks for helping. Bug fixes, presets, DSP work, packaging and docs are all
welcome, whatever their size.

## Ways to contribute

- **Report bugs**: open an [issue](https://github.com/Raul909/Tonelynx/issues) with your distro, desktop environment, and audio server (PipeWire or PulseAudio).
- **Add or tune presets**: see `src/constants.js` (`PRESET_EQ` / `PRESET_FX`).
- **Translations**: the window's strings are in `src/i18n.js` and the tray menu's in `src-tauri/src/tray.rs` (`labels`). Fix a clumsy phrase, or add a language: one table in each file, plus its code in `LANGUAGES`. Missing strings fall back to English.
- **UI polish**: the frontend lives in `src/` (React 19).
- **DSP improvements**: the audio engine is `src-tauri/src/audio.rs` (Rust).
- **Packaging**: the AppImage, Snap, `.deb` and `.rpm` builds, or a package for a distro we don't cover yet. There is no Flatpak at the moment.
- **Docs**: the README, `GUIDE.md`, and this file.

New here? Look for issues labelled **good first issue**.

## Community presets

People submit presets from the [EQ Lab](https://tonelynx.pages.dev/eq/) with "Submit to the community", which opens an issue from `.github/ISSUE_TEMPLATE/preset.yml` with the preset filled in. To accept one, listen to it (the issue has an EQ Lab link), then add an entry to `landing/presets/community.json`:

```json
{ "name": "Late night", "author": "github-login", "description": "One line on what it suits.",
  "eq": [2, 2, 1, 0, -2, -2, -1, 0, 1, 2],
  "effects": { "fidelity": 55, "ambiance": 60, "dynamic": 35, "surround": 40, "bass": 30 },
  "issue": 123 }
```

Merging to `main` redeploys the website (`.github/workflows/site.yml`), and the preset appears in the EQ Lab's Community section. The site deploys from `main` only while its version is the latest release; between a version bump and its release, the preset goes live with that release instead. Names must not clash with built-in presets.

## Project layout

| Path | What it is |
|------|-----------|
| `src/App.jsx` | The window: its state, and how the parts below fit together |
| `src/components/` | React components, one per file: the tabs, sliders, spectrum and switches |
| `src/constants.js` | Presets, EQ band labels, effect definitions |
| `src/i18n.js` | Interface languages (English is the default and fallback) |
| `src-tauri/src/audio.rs` | Rust audio engine — EQ, effects, limiter, FFT |
| `src-tauri/src/pulse.rs` | Audio routing: the Tonelynx device, capture and playback |
| `src-tauri/src/mic.rs`, `voice.rs` | The Tonelynx Microphone: its device, and the noise removal |
| `src-tauri/src/commands/` | Tauri commands (the frontend ↔ backend IPC bridge), one file per subject |
| `src-tauri/src/settings.rs` | The saved settings, and the preset and configuration files |
| `src-tauri/src/lib.rs`, `window.rs` | Starting up and shutting down; the window's lifecycle |
| `src-tauri/src/tray.rs`, `autostart.rs` | Tray icon, running in the background, starting at login |
| `src/index.css`, `src-tauri/src/theme.rs` | The dark and light themes: the page's colours, and the parts GTK draws |
| `packaging/` | The app menu entry and the software-centre description in the `.deb`, `.rpm` and AppImage |
| `snap/` | The Snap: its recipe, menu entry and icon |
| `tests/` | End-to-end tests against real audio servers, and checks of the packages |
| `landing/` | Marketing site deployed to Cloudflare Pages |
| `web/engine/` | `audio.rs` built for WebAssembly, so the website's EQ Lab runs the app's own engine (`scripts/build-web-engine.sh`) |
| `.github/workflows/` | Release automation (GitHub Releases, Snap, Pages) |

## Development setup

Install stable Rust, Node.js, [Bun](https://bun.com/docs/installation) and
the Linux audio and WebKit development libraries. CI uses Node.js 24 and
the Bun version pinned in `package.json`.

```bash
# Debian / Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libpulse-dev

# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel \
  libappindicator-gtk3-devel librsvg2-devel pulseaudio-libs-devel
```

Then:

```bash
git clone https://github.com/Raul909/Tonelynx.git
cd Tonelynx
bun install --frozen-lockfile
bun run tauri:dev      # hot-reloading dev build
```

When changing dependencies, use `bun add` or `bun remove` and commit
`bun.lock` alongside `package.json`.

## Before you open a PR

Please make sure these pass:

```bash
bun run lint                      # frontend lint
bun run build                     # frontend build
cd src-tauri && cargo test        # Rust unit tests (audio engine)
cargo fmt --check && cargo clippy # Rust formatting + lints
```

If you touch audio routing (`pulse.rs`), also run the end-to-end tests in
Docker; see [`tests/audio-routing/README.md`](tests/audio-routing/README.md).
CI runs them on every pull request either way.

If you change the layout, look at it in a small, a tall and a wide window: the
interface is sized in `rem` and scales with the window (see the top of
`src/index.css`). `tests/audio-routing/run-in-docker.sh tiles` takes
screenshots of the real app at tiling window manager sizes.

If you touch the audio engine, add or update a test in `src-tauri/src/audio.rs`
(see the existing `#[cfg(test)]` module — it covers pipeline identity, mono
preservation, and reverb stability).

## Pull request guidelines

1. **Branch** off `main` with a descriptive name (`fix/…`, `feat/…`, `docs/…`).
2. Keep PRs **focused** — one logical change per PR is easiest to review.
3. Write a clear description of **what** changed and **why**.
4. Match the surrounding code style; keep comments meaningful.
5. Update `CHANGELOG.md` (under a suitable version) when behavior changes.

## Code style

- **JavaScript/React:** follows the repo ESLint config (`bun run lint`).
- **Rust:** `cargo fmt` defaults; prefer clear, allocation-free hot paths in the
  audio loop (it runs per audio buffer in real time).

## Reporting security issues

Please **do not** open a public issue for security vulnerabilities. Instead, report
them privately via [GitHub Security Advisories](https://github.com/Raul909/Tonelynx/security/advisories/new).

## License

By contributing, you agree that your contributions will be licensed under the
project's [MIT License](https://github.com/Raul909/Tonelynx/blob/main/LICENSE).
