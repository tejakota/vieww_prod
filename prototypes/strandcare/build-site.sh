#!/usr/bin/env bash
# Build the Strandcare prototype into a folder any static host can
# serve: index.html, the wasm and its loader, the WebGPU shim, and the
# browser bridge's script under snippets/.
#
#   prototypes/strandcare/build-site.sh [out-dir]      # default: dist/ beside this script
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

# BACKEND=dom (the default) builds the website: real HTML, drawn by the
# browser. BACKEND=canvas builds the same screens drawn on a canvas by
# vieww's own renderer.
backend="${BACKEND:-dom}"
case "$backend" in
dom) features=(--features dom) ;;
canvas) features=() ;;
*)
	echo "error: BACKEND must be dom or canvas, not '$backend'." >&2
	exit 1
	;;
esac

echo "==> cargo build --release --lib --target $target (${backend})"
cargo build --release --lib --target "$target" "${features[@]}"

echo "==> wasm-bindgen --target web"
rm -rf "$out"
mkdir -p "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" \
	"target/$target/release/strandcare.wasm"
if [ "$backend" = dom ]; then
	# The stylesheet and fonts are the shared kit's.
	cp web/index.html ../kit/web/site.css "$out/"
	mkdir -p "$out/fonts"
	cp ../kit/web/fonts/* "$out/fonts/"
else
	cp web/canvas.html "$out/index.html"
	# The browser side of the WebGPU renderer; the page maps it to `vieww_gpu_web`.
	cp ../../vieww_base/crates/vieww-hal/web/vieww-gpu-web.js "$out/vieww-gpu-web.js"
fi

raw="$(wc -c < "$out/strandcare_bg.wasm" | tr -d ' ')"
gz="$(gzip -9 -c "$out/strandcare_bg.wasm" | wc -c | tr -d ' ')"
echo
echo "$out:"; (cd "$out" && find . -type f | sort | sed "s#^\./#  #")
echo "wasm: $raw bytes, $gz gzipped"
echo "Upload the whole folder, keeping its structure, to any static host (Cloudflare Pages, S3, nginx)."
echo "The host must serve .wasm as application/wasm."
