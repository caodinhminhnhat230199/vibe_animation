#!/usr/bin/env bash
# Converts every fixtures/*.vbie.json to the binary .vbie files the Flutter gallery bundles.
# Usage: scripts/build-gallery-assets.sh           (rewrite examples/flutter-gallery/assets/animations)
#        scripts/build-gallery-assets.sh --check   (fail when that folder is out of date)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
out=examples/flutter-gallery/assets/animations
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for f in fixtures/*.vbie.json; do
  (cd core && cargo run -q -p vbie-cli -- convert "../$f" "$tmp/$(basename "$f" .json)" >/dev/null)
done
if [ "${1:-}" = "--check" ]; then
  diff -r "$tmp" "$out" || { echo "gallery assets are out of date: run scripts/build-gallery-assets.sh" >&2; exit 1; }
else
  mkdir -p "$out"
  rm -f "$out"/*.vbie
  cp "$tmp"/*.vbie "$out"/
fi
