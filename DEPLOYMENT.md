# Releasing FXSound for Linux

One tag publishes everything: the GitHub Release, the Snap Store and the
website all come from the same commit and carry the same version.

## Where the version lives

| Place | File | Checked by |
|---|---|---|
| App, status bar | `package.json` (+ lock) | reference version |
| Rust crate | `src-tauri/Cargo.toml` (+ `Cargo.lock`) | `scripts/verify-version.sh` |
| Bundles | `src-tauri/tauri.conf.json` | 〃 |
| Snap | `snap/snapcraft.yaml` | 〃 (the store rejects a re-used version) |
| Software centres | `packaging/com.fxsound.linux.metainfo.xml`, newest `<release>` | 〃 |
| Website | every `landing/**/*.html`: download file names, structured data | 〃, no stale version allowed |
| Guide | `GUIDE.md` | 〃 |
| Release notes | `CHANGELOG.md`, top `## [x.y.z]` section | 〃 |

`scripts/bump-version.sh x.y.z` updates all of these except the two pieces of
prose (CHANGELOG and metainfo). CI runs `verify-version.sh` on every pull
request, so a mismatch can't be merged.

## Cutting a release

1. On a branch: `scripts/bump-version.sh 1.4.0`, write the CHANGELOG section
   and the metainfo `<release>`, and run `scripts/verify-version.sh`.
2. If the UI changed, refresh the screenshots (below), since the Snap Store
   listing and the website use them.
3. Open a pull request. CI runs the checks, the audio-routing suite on
   PipeWire and PulseAudio (Ubuntu 24.04 and 22.04), the bundles, the
   Snap build with a confined launch.
4. Merge, then tag the merge commit and push the tag:

   ```bash
   git checkout main && git pull
   git tag -a v1.4.0 -m "FXSound for Linux 1.4.0"
   git push origin v1.4.0
   ```

The tag runs `.github/workflows/release.yml`:

| Job | Result |
|---|---|
| `build` | AppImage, `.deb` and `.rpm`, and the GitHub Release with the CHANGELOG section as its notes |
| `snap` | builds the Snap and releases it to `latest/stable` |
| `deploy-landing` | builds the EQ Lab's engine from `audio.rs` (`scripts/build-web-engine.sh`), then deploys `landing/` to Cloudflare Pages production (`--branch=main`) |
| `store-listing` | pushes the Snap Store text, links, categories, icon, screenshots and banner (`scripts/snap-store-listing.py`) |

Secrets it needs: `SNAPCRAFT_TOKEN` (from `snapcraft export-login`),
`CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`.

## Checking a release

```bash
V=1.4.0
gh release view v$V --json tagName,assets --jq '.tagName, .assets[].name'
curl -s -H 'Snap-Device-Series: 16' https://api.snapcraft.io/v2/snaps/info/fxsound-linux \
  | jq -r '."channel-map"[] | select(.channel.name=="stable") | .version'
curl -sL https://fxsound-linux.pages.dev/download/ | grep -o "fxsound-linux_${V}_amd64.deb" | head -1
curl -sIL -o /dev/null -w '%{http_code}\n' \
  https://github.com/Raul909/FXSound_For_Linux/releases/latest/download/fxsound-linux_${V}_amd64.deb
```

## Website between releases

`.github/workflows/site.yml` deploys `landing/` whenever it (or `web/`) changes on `main`, as long as `main`'s version is the latest release. Otherwise the pages would link to download files that don't exist yet, and the release deploys them instead.

## Screenshots

They are real captures of the app playing audio, taken in the audio-routing
test container (`tests/audio-routing/screenshots.sh`) and laid out by
`scripts/compose-screenshots.py`, which writes `docs/screenshots/`, the
GitHub social preview, the Snap Store banner and the website images. See
[tests/audio-routing/README.md](tests/audio-routing/README.md).

## By hand, if a job fails

```bash
# Website (production)
npx wrangler pages deploy landing --project-name=fxsound-linux --branch=main

# Snap Store listing: run the "Snap Store listing" workflow from the Actions
# tab, or locally with the same credentials CI uses:
SNAPCRAFT_STORE_CREDENTIALS=... scripts/snap-store-listing.py
```

`snapcraft.io` keeps the listing in its dashboard, separate from uploads, so
text or screenshot changes between releases need that workflow run once.

## AUR

[`fxsound-linux-bin`](https://aur.archlinux.org/packages/fxsound-linux-bin)
is maintained by @lcaohoanq in the AUR's own git repository, not by the release
workflow. It downloads the release `.deb`, so after a release its `pkgver` and
checksum need updating there. Two things here can break it: renaming the
`.deb`, and replacing the `.deb` of a published release (the checksum stops
matching). If it falls behind, use "Flag package out-of-date" on its AUR page.

## Not available

There is no Flatpak: Flathub doesn't accept apps named after another company's
product, and the bundle attached to an earlier release is no longer built.
