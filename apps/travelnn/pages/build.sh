#!/bin/sh
# The folder to drop on Cloudflare Pages: the website, and the API as one
# `_worker.js`. Run `../web/build.sh` first. Needs wasm-bindgen, and
# `npm install -g binaryen esbuild` for wasm-opt, wasm2js and esbuild.
set -eu
cd "$(dirname "$0")"
out="${1:-upload}"
target="${CARGO_TARGET_DIR:-target}"
RUSTFLAGS="-C target-cpu=mvp" cargo build --release --target wasm32-unknown-unknown
rm -rf build "$out"
mkdir -p build "$out"
# Down to the first WebAssembly's instructions, which is what translates.
wasm-opt --enable-sign-ext --enable-mutable-globals --enable-nontrapping-float-to-int \
  --enable-bulk-memory --enable-bulk-memory-opt --enable-reference-types \
  --enable-multivalue --enable-call-indirect-overlong \
  --signext-lowering --llvm-nontrapping-fptoint-lowering --llvm-memory-copy-fill-lowering \
  --strip-target-features \
  "$target/wasm32-unknown-unknown/release/travelnn_pages.wasm" -o build/low.wasm
wasm-bindgen --target bundler --no-typescript --out-name api --out-dir build build/low.wasm
wasm2js -Os --mvp-features --enable-mutable-globals build/api_bg.wasm -o build/api_bg.wasm.js
sed -i.bak 's#"./api_bg.wasm"#"./api_bg.wasm.js"#' build/api.js
# wasm-bindgen notices that memory has grown by the old buffer being
# detached. Translated memory is an ordinary ArrayBuffer and never is, so
# the check becomes: is this still the current one. (Checked for, since a
# new wasm-bindgen could word it differently and the fault is silent.)
sed -i.bak -E \
  -e 's/if \(cachedDataViewMemory0 === null \|\|.*\{/if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer !== wasm.memory.buffer) {/' \
  -e 's/if \(cachedUint8ArrayMemory0 === null \|\|.*\{/if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.buffer !== wasm.memory.buffer) {/' \
  build/api_bg.js
[ "$(grep -c 'Memory0.buffer !== wasm.memory.buffer) {' build/api_bg.js)" = 2 ] || { echo "the memory checks were not found in api_bg.js"; exit 1; }
if grep -qE 'byteLength === 0|detached' build/api_bg.js; then echo "an unpatched memory check is left in api_bg.js"; exit 1; fi
# The API as a function that makes a fresh instance of it.
esbuild build/api.js --bundle --format=iife --global-name=Api --minify --target=es2022 --outfile=build/api.iife.js
{ echo "export default () => {"; cat build/api.iife.js; echo "return Api; };"; } > build/api.factory.js
cp glue.js build/glue.js
cp -R ../web/dist/. "$out/"
esbuild build/glue.js --bundle --format=esm --minify --target=es2022 --outfile="$out/_worker.js"
cp "$out/_worker.js" build/worker.mjs   # for test.mjs
# Only the API runs the function; the files are served as files.
printf '{ "version": 1, "include": ["/v1/*"], "exclude": [] }\n' > "$out/_routes.json"
echo "drop $out on Cloudflare Pages"
