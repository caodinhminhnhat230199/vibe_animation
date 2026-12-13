#!/usr/bin/env bash
# Checks that this machine has every tool the repo needs, at the pinned versions.
# Usage: scripts/doctor.sh            (check only)
#        scripts/doctor.sh --install  (also install the missing cargo tools and the pinned Rust toolchain)
set -uo pipefail
cd "$(dirname "$0")/.."

install=0
[ "${1:-}" = "--install" ] && install=1
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

fail=0
ok()   { printf '  ok    %s\n' "$1"; }
bad()  { printf '  MISS  %s\n' "$1"; fail=1; }
warn() { printf '  warn  %s\n' "$1"; }

want_rust=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
want_flutter=$(sed -n 's/.*"flutter": *"\(.*\)".*/\1/p' .fvmrc)
want_node=24
want_pnpm=$(sed -n 's/.*"packageManager": *"pnpm@\(.*\)".*/\1/p' package.json)
want_cbindgen=0.29.4

echo "Rust"
if command -v rustup >/dev/null; then
  if rustup toolchain list | grep -q "^$want_rust"; then ok "rustup toolchain $want_rust"
  elif [ $install = 1 ]; then (cd core && rustup toolchain install) && ok "installed toolchain $want_rust"
  else bad "rust toolchain $want_rust (run: cd core && rustup toolchain install)"; fi
else bad "rustup (https://rustup.rs)"; fi
for tool in cargo-llvm-cov wasm-pack; do
  if command -v $tool >/dev/null; then ok "$tool"
  elif [ $install = 1 ]; then cargo install $tool --locked && ok "installed $tool"
  else bad "$tool (cargo install $tool --locked)"; fi
done
if command -v cbindgen >/dev/null && cbindgen --version | grep -q "$want_cbindgen"; then ok "cbindgen $want_cbindgen"
elif [ $install = 1 ]; then cargo install cbindgen --version $want_cbindgen --locked && ok "installed cbindgen $want_cbindgen"
else bad "cbindgen $want_cbindgen (cargo install cbindgen --version $want_cbindgen --locked)"; fi

echo "Web"
if command -v node >/dev/null && node --version | grep -q "^v$want_node\."; then ok "node $(node --version)"
else bad "node $want_node.x"; fi
if command -v pnpm >/dev/null && [ "$(pnpm --version)" = "$want_pnpm" ]; then ok "pnpm $want_pnpm"
else bad "pnpm $want_pnpm (corepack enable && corepack prepare pnpm@$want_pnpm --activate)"; fi
[ -d node_modules ] && ok "node_modules present" || warn "node_modules missing (run: pnpm install)"

echo "Flutter"
if command -v fvm >/dev/null; then
  if fvm list 2>/dev/null | grep -q "$want_flutter"; then ok "fvm flutter $want_flutter"
  else bad "flutter $want_flutter via fvm (run: fvm install)"; fi
else bad "fvm (https://fvm.app) with flutter $want_flutter"; fi

echo "Apple (optional: iOS simulator build)"
if command -v xcodebuild >/dev/null; then ok "$(xcodebuild -version 2>/dev/null | head -1)"
else warn "xcodebuild not found (needed only for the iOS build)"; fi

echo "Git hooks"
if [ "$(git config core.hooksPath)" = "scripts/hooks" ]; then ok "pre-commit guard installed"
elif [ $install = 1 ]; then scripts/install-hooks.sh >/dev/null && ok "installed pre-commit guard"
else warn "pre-commit guard not installed (run: scripts/install-hooks.sh)"; fi

echo "Generated WASM packages (git-ignored, built locally)"
[ -f runtimes/web/src/wasm/vbie_wasm_bg.wasm ] && ok "runtime wasm" || warn "runtime wasm missing (run: scripts/build-wasm.sh)"
[ -f editor/src/wasm/vbie_editor_wasm_bg.wasm ] && ok "editor wasm" || warn "editor wasm missing (run: scripts/build-editor-wasm.sh)"

echo
if [ $fail = 0 ]; then echo "doctor: ok"; else echo "doctor: missing tools above"; fi
exit $fail
