#!/usr/bin/env bash
# Forward compatibility (P3a Call 13): builds vbie-cli from <rev> (default 573fa0f, the
# last commit before P3) in a temp dir with its own target dir, then checks that it
# validates fixtures/button.vbie{,.json} and dumps the same first-animation frames as
# today's CLI. Usage: scripts/check-forward-compat.sh [rev]
set -euo pipefail
rev=${1:-573fa0f}
root=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

git -C "$root" archive "$rev" core rust-toolchain.toml spec | tar -x -C "$tmp"
(cd "$tmp/core" && cargo build -q --release --locked -p vbie-cli --target-dir "$tmp/target")
(cd "$root/core" && cargo build -q --release --locked -p vbie-cli --target-dir "$tmp/now")
old=$tmp/target/release/vbie
now=$tmp/now/release/vbie

for f in "$root/fixtures/button.vbie" "$root/fixtures/button.vbie.json"; do
  "$old" validate "$f" >/dev/null
  for t in 0 0.25 0.5 1; do
    want=$("$now" dump "$f" --time "$t" --size 200x200)
    got=$("$old" dump "$f" --time "$t" --size 200x200)
    if [ -z "$want" ] || [ "$got" != "$want" ]; then
      diff <(echo "$want") <(echo "$got") >&2 || true
      echo "error: $(basename "$f") at t=$t draws differently on $rev" >&2
      exit 1
    fi
  done
done
echo "ok: button plays its first animation on $rev"
