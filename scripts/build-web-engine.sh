#!/bin/bash
# Build the audio engine for the website's EQ Lab:
#   src-tauri/src/audio.rs  ->  landing/assets/engine.wasm
# Needs the wasm32 target: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --quiet --release --target wasm32-unknown-unknown --manifest-path web/engine/Cargo.toml
install -m 644 web/engine/target/wasm32-unknown-unknown/release/tonelynx_web_engine.wasm landing/assets/engine.wasm
echo "landing/assets/engine.wasm: $(wc -c < landing/assets/engine.wasm) bytes"
