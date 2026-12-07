#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
wasm-pack build core/crates/vbie-wasm --target web --out-dir ../../../runtimes/web/src/wasm --release
