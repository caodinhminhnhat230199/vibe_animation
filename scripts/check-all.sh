#!/usr/bin/env bash
# Runs every gate CI runs, locally, in order. Stops at the first failure.
# Usage: scripts/check-all.sh           (everything, including Flutter and the forward-compat check)
#        scripts/check-all.sh --quick   (Rust tests + lints, web/editor tests; no coverage, no Flutter)
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
quick=0
[ "${1:-}" = "--quick" ] && quick=1
step() { printf '\n==> %s\n' "$1"; }

step "Rust: codegen is up to date"
(cd core && cargo run -q -p vbie-codegen \
  && test -z "$(git status --porcelain -- crates/vbie-schema/src/generated.rs ../runtimes/web/src/generated ../runtimes/flutter/lib/src/generated)")
scripts/export-agent-tools.sh --check

step "Fixtures validate"
(cd core && for f in ../fixtures/*.vbie.json ../fixtures/*.vbie; do cargo run -q -p vbie-cli -- validate "$f" >/dev/null || exit 1; done)

step "Flutter gallery assets are up to date"
scripts/build-gallery-assets.sh --check

step "Layer dependencies"
scripts/check-layers.sh

step "Rust: tests, clippy, fmt"
(cd core && cargo test --workspace -q && cargo clippy --all-targets -q -- -D warnings && cargo fmt --check)
# The opt-in wgpu backend: lint always; its tests skip without a GPU adapter.
(cd core && cargo clippy -q -p vbie-gpu --features hardware --all-targets -- -D warnings && cargo test -q -p vbie-gpu --features hardware --test hardware)

if [ $quick = 0 ]; then
  step "Rust: coverage gates (aggregate, editor-core, runtime)"
  (cd core \
    && cargo llvm-cov -q --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90 \
    && cargo llvm-cov -q -p vbie-editor-core --fail-under-lines 90 \
    && cargo llvm-cov -q -p vbie-runtime --fail-under-lines 90)

  step "FFI header and keep-alive table"
  (cd core/crates/vbie-ffi && cbindgen --config cbindgen.toml --output include/vbie.h && git diff --exit-code -- include/vbie.h)
  scripts/check-ffi-keepalive.sh

  step "Forward compatibility (pre-P3 CLI still plays new files)"
  scripts/check-forward-compat.sh
fi

step "WASM packages"
scripts/build-wasm.sh >/dev/null
scripts/build-editor-wasm.sh >/dev/null

step "Web / React / editor: tests, tsc, lint, builds"
pnpm -r test
for p in @vbie/web @vbie/react @vbie/editor @vbie/agent-gateway web-gallery; do
  pnpm --filter "$p" exec tsc --noEmit
done
pnpm --filter @vbie/web lint && pnpm --filter @vbie/react lint && pnpm --filter @vbie/editor lint && pnpm --filter @vbie/agent-gateway lint
pnpm --filter @vbie/editor build >/dev/null && pnpm --filter web-gallery build >/dev/null

if [ $quick = 0 ]; then
  step "Editor in Chrome (needs Google Chrome installed)"
  pnpm --filter @vbie/editor test:e2e

  step "Flutter plugin and gallery"
  (cd core && cargo build -q -p vbie-ffi --release)
  lib="$PWD/core/target/release/libvbie_ffi.dylib"
  [ -f "$lib" ] || lib="$PWD/core/target/release/libvbie_ffi.so"
  (cd runtimes/flutter && fvm flutter pub get >/dev/null && VBIE_FFI_LIB="$lib" fvm flutter test && fvm dart analyze --fatal-infos)
  (cd examples/flutter-gallery && fvm flutter pub get >/dev/null && VBIE_FFI_LIB="$lib" fvm flutter test && fvm dart analyze --fatal-infos)
  VBIE_FFI_LIB="$lib" scripts/check-codegen-types.sh
fi

step "Goldens untouched"
git diff --exit-code --stat -- fixtures

printf '\ncheck-all: ok\n'
