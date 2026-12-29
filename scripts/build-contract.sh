#!/bin/sh
# Compiles the contracts and puts them in prebuilt/, where the tests, the page and the
# scripts take them. Only needed after a change in the Rust code.
set -eu
cd "$(dirname "$0")/.."
for package in schedule faucet; do
    [ -d "contracts/$package" ] || continue
    stellar contract build --package "$package" --out-dir prebuilt
done
ls -l prebuilt/*.wasm
