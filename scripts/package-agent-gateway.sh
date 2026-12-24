#!/bin/sh
# Builds the agent gateway and writes what the editor's "Connect" card downloads into a deployed editor
# folder: install.sh (macOS), install.ps1 (Windows) and agent-gateway.tgz (the compiled gateway; it has no runtime dependencies).
#   scripts/package-agent-gateway.sh editor/dist
set -eu
OUT="${1:?usage: scripts/package-agent-gateway.sh <deployed editor folder>}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
rm -rf "$ROOT/packages/agent-gateway/dist" # no stale modules from older builds
pnpm --dir "$ROOT" --filter @vbie/agent-gateway build
mkdir -p "$OUT"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$ROOT"/packages/agent-gateway/dist/*.js "$STAGE/"
printf '{ "type": "module" }\n' > "$STAGE/package.json" # the compiled files are ES modules
tar -czf "$OUT/agent-gateway.tgz" -C "$STAGE" .
cp "$ROOT/packages/agent-gateway/install/install.sh" "$ROOT/packages/agent-gateway/install/install.ps1" "$OUT/"
echo "Wrote agent-gateway.tgz, install.sh and install.ps1 to $OUT"
