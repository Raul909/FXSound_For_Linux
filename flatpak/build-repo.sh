#!/bin/bash
# Build the Flatpak from a release .deb into a signed Flatpak repository, and
# make the files that point at it. CI runs it with a throwaway key on every
# pull request; flatpak-repo.yml runs it with the real one for each release.
#
# Runs in the ghcr.io/flathub-infra/flatpak-github-actions:gnome-51 image,
# which has flatpak-builder and the GNOME 51 SDK.
#
# Usage: GPG_HOMEDIR=... GPG_KEY_ID=... flatpak/build-repo.sh <.deb> <out-dir> <site-url>
#
# <site-url> is where <out-dir> will be served, such as
# https://raul909.github.io/FXSound_For_Linux. It gets:
#   repo/                      the repository, signed with GPG_KEY_ID
#   fxsound-linux.flatpakref   installs FXSound and adds the repository
#   fxsound-linux.flatpakrepo  adds the repository only
#   fxsound-linux.gpg          the public key
#   icon.png, index.html       what a browser shows
# and next to it, not for the site:
#   fxsound-linux.flatpak      a bundle file that installs FXSound and adds
#                              the repository, so it updates too
set -euo pipefail
[ $# -eq 3 ] || { echo "usage: $0 <.deb> <out-dir> <site-url>" >&2; exit 2; }
: "${GPG_HOMEDIR:?the GnuPG folder with the signing key}" "${GPG_KEY_ID:?the signing key}"
DEB="$(realpath "$1")"
OUT="$2"
SITE="${3%/}"
APP=io.github.Raul909.FXSound_For_Linux
BRANCH=stable
RUNTIME_REPO=https://dl.flathub.org/repo/flathub.flatpakrepo
HERE="$(cd "$(dirname "$0")" && pwd)"
TITLE="FXSound for Linux"
COMMENT="Equalizer, sound enhancer and microphone noise suppression"
HOMEPAGE=https://fxsound-linux.pages.dev/

mkdir -p "$OUT"
OUT="$(realpath "$OUT")"
SIGN=(--gpg-sign="$GPG_KEY_ID" --gpg-homedir="$GPG_HOMEDIR")

echo "=== building $APP"
cp "$DEB" "$HERE/fxsound-linux.deb"
# As flatpak/flatpak-github-actions does: no FUSE in a container, and a
# display and a session bus for the build's tools.
SESSION=()
command -v dbus-run-session >/dev/null && SESSION=(dbus-run-session --)
"${SESSION[@]}" xvfb-run --auto-servernum flatpak-builder \
    --repo="$OUT/repo" "${SIGN[@]}" \
    --disable-rofiles-fuse --install-deps-from=flathub --force-clean \
    --default-branch="$BRANCH" --arch=x86_64 \
    --subject="FXSound $(dpkg-deb -f "$DEB" Version 2>/dev/null || basename "$DEB")" \
    "$HERE/build-flatpak" "$HERE/$APP.yml"

echo "=== signing the summary"
# The summary lists what the repository has, and its signature is what
# clients check first. build-update-repo also adds the AppStream data
# (GNOME Software and Discover show the app from it) and static deltas.
flatpak build-update-repo "${SIGN[@]}" --generate-static-deltas --prune \
    --title="$TITLE" --comment="$COMMENT" --homepage="$HOMEPAGE" \
    --icon="$SITE/icon.png" --default-branch="$BRANCH" "$OUT/repo"

gpg --homedir "$GPG_HOMEDIR" --export "$GPG_KEY_ID" >"$OUT/fxsound-linux.gpg"
KEY="$(base64 -w0 "$OUT/fxsound-linux.gpg")"

echo "=== the bundle"
# --repo-url and --gpg-keys: installing the bundle adds the repository, with
# its key, as the app's origin, so `flatpak update` and software centres
# update it from there.
flatpak build-bundle --runtime-repo="$RUNTIME_REPO" --repo-url="$SITE/repo/" \
    --gpg-keys="$OUT/fxsound-linux.gpg" --arch=x86_64 \
    "$OUT/repo" "$OUT/../fxsound-linux.flatpak" "$APP" "$BRANCH"

echo "=== the files that point at the repository"
cat >"$OUT/fxsound-linux.flatpakref" <<EOF
[Flatpak Ref]
Name=$APP
Branch=$BRANCH
Title=$TITLE
Comment=$COMMENT
Homepage=$HOMEPAGE
Icon=$SITE/icon.png
Url=$SITE/repo/
SuggestRemoteName=fxsound-linux
RuntimeRepo=$RUNTIME_REPO
IsRuntime=false
GPGKey=$KEY
EOF
cat >"$OUT/fxsound-linux.flatpakrepo" <<EOF
[Flatpak Repo]
Title=$TITLE
Comment=$COMMENT
Homepage=$HOMEPAGE
Icon=$SITE/icon.png
Url=$SITE/repo/
DefaultBranch=$BRANCH
GPGKey=$KEY
EOF
install -m644 "$HERE/../src-tauri/icons/128x128.png" "$OUT/icon.png"
cat >"$OUT/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>$TITLE: Flatpak repository</title>
<style>
body { font: 16px/1.5 system-ui, sans-serif; max-width: 44rem; margin: 3rem auto; padding: 0 1rem; color: #1b1b1b; }
pre { background: #f3f1ec; padding: .75rem 1rem; overflow-x: auto; }
</style>
</head>
<body>
<h1>$TITLE: Flatpak repository</h1>
<p>This is FXSound's own Flatpak repository. Install from it once and FXSound
updates with your other Flatpaks, from the terminal or your software centre.
It isn't Flathub.</p>
<pre>flatpak install --user $SITE/fxsound-linux.flatpakref</pre>
<p>Or open <a href="fxsound-linux.flatpakref">fxsound-linux.flatpakref</a>
with your software centre. To add the repository without installing:</p>
<pre>flatpak remote-add --user --if-not-exists fxsound-linux $SITE/fxsound-linux.flatpakrepo</pre>
<p>The repository is signed with
<a href="fxsound-linux.gpg">this key</a>. More on the
<a href="$HOMEPAGE">FXSound for Linux website</a>.</p>
</body>
</html>
EOF
rm -rf "$HERE/build-flatpak" "$HERE/fxsound-linux.deb"
flatpak repo "$OUT/repo" | sed 's/^/    /'
echo "=== done: $OUT"
