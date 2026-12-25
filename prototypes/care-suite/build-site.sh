#!/usr/bin/env bash
# Build the Care Operations Suite prototype into a folder any static host can
# serve: index.html, care_suite.js and care_suite_bg.wasm.
#
#   prototypes/care-suite/build-site.sh [out-dir]      # default: dist/ beside this script
#
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version
# this folder's Cargo.lock pins (the script says which if it is missing).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out="${1:-$here/dist}"
case "$out" in /*) ;; *) out="$PWD/$out" ;; esac
cd "$here"

target="wasm32-unknown-unknown"
wanted="$(sed -n '/^name = "wasm-bindgen"$/,/^version/ s/^version = "\(.*\)"/\1/p' Cargo.lock | head -1)"
if ! command -v wasm-bindgen >/dev/null; then
	echo "error: wasm-bindgen is not on PATH." >&2
	echo "       cargo install wasm-bindgen-cli --version $wanted" >&2
	exit 1
fi
have="$(wasm-bindgen --version | awk '{print $2}')"
if [ "$have" != "$wanted" ]; then
	echo "error: wasm-bindgen $have, but Cargo.lock pins wasm-bindgen $wanted." >&2
	echo "       cargo install wasm-bindgen-cli --version $wanted --force" >&2
	exit 1
fi

echo "==> cargo build --release --lib --target $target"
cargo build --release --lib --target "$target"

echo "==> wasm-bindgen --target web"
rm -rf "$out"
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" \
	"target/$target/release/care_suite.wasm"
cp web/index.html "$out/index.html"

raw="$(wc -c < "$out/care_suite_bg.wasm" | tr -d ' ')"
gz="$(gzip -9 -c "$out/care_suite_bg.wasm" | wc -c | tr -d ' ')"
echo
echo "$out: index.html, care_suite.js, care_suite_bg.wasm"
echo "wasm: $raw bytes, $gz gzipped"
echo "Upload the three files together to any static host (Cloudflare Pages, S3, nginx)."
echo "The host must serve .wasm as application/wasm."
