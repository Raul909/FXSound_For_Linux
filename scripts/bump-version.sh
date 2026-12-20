#!/bin/bash
# Set the release version everywhere it is written down, then check it.
#
#   scripts/bump-version.sh 1.4.0
#
# Updates package.json + lock, Cargo.toml + Cargo.lock, tauri.conf.json,
# snapcraft.yaml, every page of the website (download file names, structured
# data, labels) and GUIDE.md. The CHANGELOG entry and the AppStream <release>
# are prose, so they stay yours to write; verify-version.sh fails until they
# exist, which is the point.
set -euo pipefail
cd "$(dirname "$0")/.."

NEW="${1:-}"
if ! [[ "$NEW" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: $0 X.Y.Z" >&2
    exit 2
fi
OLD=$(node -p "require('./package.json').version")
if [ "$OLD" = "$NEW" ]; then
    echo "Already at $NEW."
    exit 0
fi
O=${OLD//./\\.}
echo "Bumping $OLD -> $NEW"

# npm keeps package.json and package-lock.json in step.
npm version "$NEW" --no-git-tag-version >/dev/null

# -i.bak works with both GNU and BSD sed; the backups are removed below.
sed -i.bak -E "s/^version = \"$O\"/version = \"$NEW\"/" src-tauri/Cargo.toml
perl -0pi -e "s/(name = \"fxsound-linux\"\nversion = \")$O\"/\${1}$NEW\"/" src-tauri/Cargo.lock
sed -i.bak -E "s/\"version\": \"$O\"/\"version\": \"$NEW\"/" src-tauri/tauri.conf.json
sed -i.bak -E "s/^version: '$O'/version: '$NEW'/" snap/snapcraft.yaml
sed -i.bak "s/$O/$NEW/g" GUIDE.md
find landing -name '*.html' -exec sed -i.bak "s/$O/$NEW/g" {} +
rm -f src-tauri/Cargo.toml.bak src-tauri/tauri.conf.json.bak snap/snapcraft.yaml.bak GUIDE.md.bak
find landing -name '*.html.bak' -delete

cat <<EOF

Now write the release notes:
  - CHANGELOG.md: a "## [$NEW] - $(date +%Y-%m-%d)" section at the top
    (release.yml publishes it as the GitHub release notes);
  - io.github.Raul909.FXSound_For_Linux.metainfo.xml: a <release version="$NEW"> entry first.
Then run scripts/verify-version.sh.
EOF
