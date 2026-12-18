#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build core/crates/vbie-editor-wasm --target web --out-dir ../../../editor/src/wasm --release

wasm_file="editor/src/wasm/vbie_editor_wasm_bg.wasm"
if command -v wasm-opt >/dev/null 2>&1; then
  tmp="${wasm_file}.opt"
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int "$wasm_file" -o "$tmp"
  mv "$tmp" "$wasm_file"
elif [ "${VBIE_REQUIRE_WASM_OPT:-0}" = "1" ]; then
  echo "error: VBIE_REQUIRE_WASM_OPT=1 set, but wasm-opt not found" >&2
  exit 1
fi
