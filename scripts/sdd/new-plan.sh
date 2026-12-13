#!/usr/bin/env bash
# Splits a plan into the git-ignored working folder used by the task loop.
# Usage: scripts/sdd/new-plan.sh docs/superpowers/plans/<plan>.md
#   -> .sdd/<plan>/shared-contracts.md, task-N-brief.md, plan-path, progress.md (ledger; kept if it exists)
set -euo pipefail
cd "$(dirname "$0")/../.."
plan=${1:?usage: scripts/sdd/new-plan.sh <plan.md>}
[ -f "$plan" ] || { echo "no such plan: $plan" >&2; exit 1; }
name=$(basename "$plan" .md)
dir=".sdd/$name"
mkdir -p "$dir"
python3 - "$plan" "$dir" <<'PY'
import re, sys
plan, d = sys.argv[1], sys.argv[2]
s = open(plan).read()
parts = re.split(r'(?m)^(?=### Task \d+)', s)
if len(parts) < 2:
    sys.exit('plan has no "### Task N" sections')
open(f'{d}/shared-contracts.md', 'w').write(parts[0])
for t in parts[1:]:
    n = re.match(r'### Task (\d+)', t).group(1)
    open(f'{d}/task-{n}-brief.md', 'w').write(t)
open(f'{d}/plan-path', 'w').write(plan + '\n')
print(f'{len(parts) - 1} task briefs in {d}')
PY
if [ ! -f "$dir/progress.md" ]; then
  sed "s|{{PLAN}}|$plan|; s|{{BASE}}|$(git rev-parse --short HEAD)|; s|{{BRANCH}}|$(git branch --show-current)|" \
    docs/process/templates/ledger.md > "$dir/progress.md"
  echo "ledger created: $dir/progress.md"
fi
