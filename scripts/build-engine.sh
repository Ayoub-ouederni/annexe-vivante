#!/bin/sh
# Compiles the engine for the browser, and puts the result in prebuilt/.
set -eu
cd "$(dirname "$0")/.."
cargo build --quiet --release --target wasm32v1-none -p engine-web
mkdir -p prebuilt
cp target/wasm32v1-none/release/engine_web.wasm prebuilt/engine.wasm
echo "prebuilt/engine.wasm: $(wc -c <prebuilt/engine.wasm | tr -d ' ') bytes"
