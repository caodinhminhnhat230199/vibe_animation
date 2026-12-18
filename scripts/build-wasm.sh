#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build core/crates/vbie-wasm --target web --out-dir ../../../runtimes/web/src/wasm --release

wasm_file="runtimes/web/src/wasm/vbie_wasm_bg.wasm"
if command -v wasm-opt >/dev/null 2>&1; then
  tmp="${wasm_file}.opt"
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int "$wasm_file" -o "$tmp"
  mv "$tmp" "$wasm_file"
elif [ "${VBIE_REQUIRE_WASM_OPT:-0}" = "1" ]; then
  echo "error: VBIE_REQUIRE_WASM_OPT=1 set, but wasm-opt not found" >&2
  exit 1
fi

raw_bytes=$(wc -c <"$wasm_file" | tr -d ' ')
gz_bytes=$(gzip -c "$wasm_file" | wc -c | tr -d ' ')
max_gz=$((512 * 1024))
printf 'vbie_wasm_bg.wasm: raw=%s B, gzip=%s B (budget=%s B)\n' "$raw_bytes" "$gz_bytes" "$max_gz"
if [ "$gz_bytes" -gt "$max_gz" ]; then
  echo "error: vbie_wasm_bg.wasm gzip size $gz_bytes exceeds budget $max_gz" >&2
  exit 1
fi
