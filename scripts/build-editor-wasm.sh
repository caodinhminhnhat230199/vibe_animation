#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build core/crates/vbie-editor-wasm --target web --out-dir ../../../editor/src/wasm --release
