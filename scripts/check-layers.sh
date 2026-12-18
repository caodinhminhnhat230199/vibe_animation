#!/usr/bin/env bash
# Verifies AGENTS.md layer boundaries across Rust workspace crates and TypeScript packages.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"

fail() {
  echo "layer check failed: $*" >&2
  exit 1
}

# 1. No runtime crate may depend on vbie-editor-core.
editor_inv=$(cd "$root/core" && cargo tree -i vbie-editor-core --workspace -e normal --prefix none | awk '{print $1}' | sort -u)
for pkg in $editor_inv; do
  case "$pkg" in
    vbie-editor-core|vbie-editor-wasm|vbie-cli) ;;
    *) fail "disallowed dependent on vbie-editor-core: $pkg" ;;
  esac
done

# 2. vbie-draw and vbie-format must not depend on each other.
if (cd "$root/core" && cargo tree -p vbie-draw -e normal --prefix none | grep -qE '^vbie-format\b'); then
  fail "vbie-draw must not depend on vbie-format"
fi
if (cd "$root/core" && cargo tree -p vbie-format -e normal --prefix none | grep -qE '^vbie-draw\b'); then
  fail "vbie-format must not depend on vbie-draw"
fi

# 3. vbie-raster depends on vbie-draw only (never runtime, format, or editor-core).
if (cd "$root/core" && cargo tree -p vbie-raster -e normal --prefix none | grep -qE '^(vbie-runtime|vbie-format|vbie-editor-core)\b'); then
  fail "vbie-raster depends on disallowed higher crate"
fi

# 4. If vbie-gpu exists in workspace, no runtime crate may depend on it.
if grep -q 'crates/vbie-gpu' "$root/core/Cargo.toml"; then
  gpu_inv=$(cd "$root/core" && cargo tree -i vbie-gpu --workspace -e normal --prefix none | awk '{print $1}' | sort -u)
  for pkg in $gpu_inv; do
    case "$pkg" in
      vbie-gpu) ;;
      *) fail "no workspace crate may depend on experimental vbie-gpu (found $pkg)" ;;
    esac
  done
fi

# 5. TypeScript runtimes must never import from editor or agent-gateway.
if grep -rnE "from ['\"].*(editor/|@vbie/editor|@vbie/agent-gateway)" "$root/runtimes/web/src" "$root/runtimes/react/src"; then
  fail "runtimes/{web,react} must not import editor or agent-gateway"
fi

echo "ok: layer boundaries clean"
