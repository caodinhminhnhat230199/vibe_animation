#!/usr/bin/env bash
# Fails unless the SPM keep-alive table (vbie_flutter.c) declares and lists exactly
# the functions vbie.h declares. Usage: scripts/check-ffi-keepalive.sh [vbie.h] [vbie_flutter.c]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
header=${1:-$root/core/crates/vbie-ffi/include/vbie.h}
table=${2:-$root/runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/vbie_flutter.c}

names() { grep -v '^[[:space:]]*//' | grep -oE "$1" | grep -oE 'vbie_[a-z0-9_]+' | sort -u; }
declared=$(names '\bvbie_[a-z0-9_]+\(' <"$header")
externs=$(names '^extern void vbie_[a-z0-9_]+\(' <"$table")
kept=$(names '\(void \*\)vbie_[a-z0-9_]+' <"$table")

ok=1
for list in externs kept; do
  if [ "${!list}" != "$declared" ]; then
    ok=0
    echo "vbie_flutter.c $list differ from vbie.h:" >&2
    diff <(echo "$declared") <(echo "${!list}") >&2 || true
  fi
done
[ "$ok" = 1 ] && echo "ok: $(echo "$declared" | wc -l | tr -d ' ') functions kept alive"
[ "$ok" = 1 ]
