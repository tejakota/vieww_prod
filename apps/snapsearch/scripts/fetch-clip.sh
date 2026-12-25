#!/usr/bin/env bash
# Fetch the CLIP model SnapSearch searches with, for a desktop run or a
# phone build on a machine that should not download during the build.
#
#   ./scripts/fetch-clip.sh [target-dir]     # default: ./models/clip
#
# Then, to run on a desktop:
#   SNAPSEARCH_CLIP_DIR="$PWD/models/clip" cargo run
# or to build a phone app from the local copy:
#   SNAPSEARCH_MODEL_DIR="$PWD/models/clip" cargo apk build --lib --profile dist
#
# About 340 MB (TinyCLIP ViT-40M/32, MIT licence). Everything runs on the
# device afterwards — no photo and no query leaves it. Set MODEL to any
# repository in Hugging Face's CLIPModel layout to try another, e.g.
#   MODEL=openai/clip-vit-base-patch32 ./scripts/fetch-clip.sh
set -euo pipefail

DIR="${1:-models/clip}"
MODEL="${MODEL:-wkcn/TinyCLIP-ViT-40M-32-Text-19M-LAION400M}"
REPO="https://huggingface.co/$MODEL/resolve/main"

command -v curl >/dev/null 2>&1 || { echo "error: this script needs 'curl' on PATH" >&2; exit 1; }
mkdir -p "$DIR"

for file in config.json model.safetensors; do
  target="$DIR/$file"
  if [ -s "$target" ]; then
    echo "have    $file"
    continue
  fi
  echo "fetch   $file"
  # `--fail` so an HTML error page is never written out as if it were a model.
  curl --fail --location --retry 3 --progress-bar --output "$target.partial" "$REPO/$file"
  mv "$target.partial" "$target"
done

echo
echo "model in $DIR"
