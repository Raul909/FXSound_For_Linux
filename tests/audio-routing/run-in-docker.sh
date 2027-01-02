#!/bin/bash
# Build Tonelynx and run the audio-routing suite in a throwaway container.
# Usage: tests/audio-routing/run-in-docker.sh [pw|pa|pa22|tiles]
#   pw    PipeWire 1.0 (Ubuntu 24.04)
#   pa    PulseAudio 16 (Ubuntu 24.04)
#   pa22  PulseAudio 15.99 (Ubuntu 22.04, Linux Mint 21)
#   tiles the window in a tiling compositor instead (tests/tiling.sh);
#         screenshots go to tiles/
# Needs the frontend built first (bun install --frozen-lockfile && bun run build).
set -euo pipefail
MODE="${1:-pw}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TEST=tests/audio-routing/verify.sh
case "$MODE" in
    pw)   SERVER=pipewire;   BASE=ubuntu:24.04; SUITE=pw ;;
    pa)   SERVER=pulseaudio; BASE=ubuntu:24.04; SUITE=pa ;;
    pa22) SERVER=pulseaudio; BASE=ubuntu:22.04; SUITE=pa ;;
    tiles) MODE=pw; SERVER=pipewire; BASE=ubuntu:24.04; SUITE=pw; TEST=tests/tiling.sh
           mkdir -p "$ROOT/tiles" && chmod 777 "$ROOT/tiles" ;;
    *) echo "usage: $0 [pw|pa|pa22|tiles]" >&2; exit 2 ;;
esac
[ -f "$ROOT/dist/index.html" ] || { echo "Build the frontend first: bun install --frozen-lockfile && bun run build" >&2; exit 1; }

docker build --build-arg SERVER="$SERVER" --build-arg BASE="$BASE" -t "tonelynx-routing-$MODE" "$ROOT/tests/audio-routing"
docker volume create tonelynx-routing-cargo >/dev/null
docker volume create "tonelynx-routing-target-$MODE" >/dev/null
docker run --rm -u root -v tonelynx-routing-cargo:/c -v "tonelynx-routing-target-$MODE":/t \
    "tonelynx-routing-$MODE" chown -R tester:tester /c /t
docker run --rm -v "$ROOT":/src \
    -v tonelynx-routing-cargo:/home/tester/.cargo/registry \
    -v "tonelynx-routing-target-$MODE":/home/tester/target \
    -e CARGO_TARGET_DIR=/home/tester/target \
    -e APP_BIN=/home/tester/target/debug/tonelynx \
    -e OUT=/src/tiles \
    "tonelynx-routing-$MODE" bash -c \
    "cd /src/src-tauri && cargo build --features tauri/custom-protocol && /src/$TEST $SUITE"
