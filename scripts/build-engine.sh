#!/bin/sh
# Compiles the engine for the browser, and puts the result in prebuilt/. Twice: engine.wasm has
# the limits of the contract, old.wasm reads any workbook and prepares it.
set -eu
cd "$(dirname "$0")/.."
mkdir -p prebuilt
build() {
    cargo build --quiet --release --target wasm32v1-none -p engine-web --target-dir "target/$1" $2
    cp "target/$1/wasm32v1-none/release/engine_web.wasm" "prebuilt/$1.wasm"
    echo "prebuilt/$1.wasm: $(wc -c <"prebuilt/$1.wasm" | tr -d ' ') bytes"
}
build engine ""
build old "--features old"
