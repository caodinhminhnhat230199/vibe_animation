#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../core"

scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
for target in fuzz_binary_read fuzz_json_read fuzz_draw_decode fuzz_svg_import; do
  corpus="$scratch/$target"
  mkdir -p "$corpus"
  case "$target" in
    fuzz_binary_read) cp ../fixtures/bounce.vbie "$corpus" ;;
    fuzz_json_read) cp ../fixtures/bounce.vbie.json "$corpus" ;;
    fuzz_draw_decode) cp ../fixtures/golden/bounce/t0000.bin "$corpus" ;;
    fuzz_svg_import) cp crates/vbie-editor-core/tests/svg/basic.svg "$corpus" ;;
  esac
  cargo +nightly-2026-12-01 fuzz run "$target" "$corpus" -- \
    -runs=2000 -max_total_time=10 -max_len=65536 -timeout=3
done
