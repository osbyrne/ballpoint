#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"

echo "Building sample Wasm apps..."
cargo build --manifest-path "$ROOT_DIR/apps/Cargo.toml" --target wasm32-unknown-unknown --release

mkdir -p "$ROOT_DIR/site/public/examples"
cp "$ROOT_DIR/apps/target/wasm32-unknown-unknown/release/paint_pad.wasm" \
  "$ROOT_DIR/site/public/examples/paintpad.wasm"
cp "$ROOT_DIR/apps/target/wasm32-unknown-unknown/release/hello_pixels.wasm" \
  "$ROOT_DIR/site/public/examples/hellopixels.wasm"
cp "$ROOT_DIR/apps/target/wasm32-unknown-unknown/release/ballpoint_shell.wasm" \
  "$ROOT_DIR/site/public/examples/ballpoint.wasm"

ls -lh "$ROOT_DIR/site/public/examples"
