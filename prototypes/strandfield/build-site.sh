#!/usr/bin/env bash
# Build the Strandfield prototype into a folder any static host can serve:
# index.html, the stylesheet, the wasm and its loader, and the fonts.
#
#   prototypes/strandfield/build-site.sh [out-dir]      # default: dist/ beside this script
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
mkdir -p "$out/fonts"
wasm-bindgen --target web --no-typescript --out-dir "$out" \
	"target/$target/release/strandfield.wasm"
# The stylesheets, gesture script and fonts are the shared kit's.
cp web/index.html ../kit/web/strand.css ../kit/web/icons.css ../kit/web/strand.js ../kit/web/icons-LICENSE.txt "$out/"
cp ../kit/web/fonts/* "$out/fonts/"

raw="$(wc -c < "$out/strandfield_bg.wasm" | tr -d ' ')"
gz="$(gzip -9 -c "$out/strandfield_bg.wasm" | wc -c | tr -d ' ')"
echo
echo "$out:"; (cd "$out" && find . -type f | sort | sed "s#^\./#  #")
echo "wasm: $raw bytes, $gz gzipped"
echo "Upload the whole folder, keeping its structure, to any static host (Cloudflare Pages, S3, nginx)."
echo "The host must serve .wasm as application/wasm."
