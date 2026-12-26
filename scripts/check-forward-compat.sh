#!/usr/bin/env bash
# Forward compatibility (P3a Call 13): builds vbie-cli from <rev> (default af0525f, the
# last commit before P3, tip of feat/p2-editor) in a temp dir with its own target dir, then checks that it
# validates fixtures/button.vbie{,.json} and that its `dump` at t = 0, 0.25, 0.5, 1
# (200x200, no state machine) equals today's CLI's.
# Usage: scripts/check-forward-compat.sh [rev]. OLD_CLI=<path> skips the old build and
# uses that binary instead (CI runs OLD_CLI=/usr/bin/true to see the check fail).
set -euo pipefail
rev=${1:-af0525f658e169ec34754f6dd7e20209ed9ab9c2}
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

old=${OLD_CLI:-}
if [ -z "$old" ]; then
  git -C "$root" archive "$rev" core rust-toolchain.toml spec | tar -x -C "$tmp"
  (cd "$tmp/core" && cargo build -q --release --locked -p vbie-cli --target-dir "$tmp/target")
  old=$tmp/target/release/vbie
fi
(cd "$root/core" && cargo build -q --release --locked -p vbie-cli --target-dir "$tmp/now")
now=$tmp/now/release/vbie

for f in "$root/fixtures/button.vbie" "$root/fixtures/button.vbie.json"; do
  "$old" validate "$f" >/dev/null
  for t in 0 0.25 0.5 1; do
    want=$("$now" dump "$f" --time "$t" --size 200x200)
    got=$("$old" dump "$f" --time "$t" --size 200x200)
    if [ -z "$want" ] || [ "$got" != "$want" ]; then
      diff <(echo "$want") <(echo "$got") >&2 || true
      echo "error: $(basename "$f") at t=$t draws differently on ${OLD_CLI:-$rev}" >&2
      exit 1
    fi
  done
done
echo "ok: button plays its first animation on $rev"

# The pre-P3 1.0 CLI must reject masks (1.1), text (1.2), rig (1.3/1.4), layer effects (1.5), multi-effects (1.6), mesh (1.7), components-vm/auto-layout (1.8), and text-path (1.11).
if [ -z "${OLD_CLI:-}" ]; then
  for req in "$root/fixtures/masks.vbie.json" "$root/fixtures/text.vbie.json" "$root/fixtures/rig-skin.vbie.json" "$root/fixtures/rig-ik.vbie.json" "$root/fixtures/layer-effects.vbie.json" "$root/fixtures/multi-effects.vbie.json" "$root/fixtures/mesh-rig.vbie.json" "$root/fixtures/components-vm.vbie.json" "$root/fixtures/auto-layout.vbie.json" "$root/fixtures/text-path.vbie.json"; do
    if err=$("$old" validate "$req" 2>&1); then
      echo "error: expected pre-P3 1.0 CLI to reject $(basename "$req")" >&2
      exit 1
    fi
    if ! printf '%s' "$err" | grep -qi "unsupported"; then
      echo "error: expected UnsupportedVersion error from $rev on $(basename "$req"), got: $err" >&2
      exit 1
    fi
    echo "ok: pre-P3 1.0 CLI rejects $(basename "$req") ($err)"
  done
fi
