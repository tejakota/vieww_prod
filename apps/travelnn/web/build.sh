#!/bin/sh
# Build the website: the same crate, for the browser.
#   web/build.sh [out-dir]      (default: web/dist)
# Needs: rustup target add wasm32-unknown-unknown, and a wasm-bindgen CLI of
# the same version as the `wasm-bindgen` in Cargo.lock.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-"$here/web/dist"}
target=${CARGO_TARGET_DIR:-"$here/target"}
cd "$here"
cargo build --lib --target wasm32-unknown-unknown --profile dist
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name travelnn \
  "$target/wasm32-unknown-unknown/dist/travelnn.wasm"
cp "$here/web/index.html" "$here/web/style.css" "$out/"
mkdir -p "$out/fonts" && cp "$here"/web/fonts/*.ttf "$out/fonts/"
echo "site in $out: serve it over http (python3 -m http.server -d $out)"
