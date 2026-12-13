#!/usr/bin/env bash
# Prints a ready-to-paste prompt for a fresh agent session (any agent product).
# Usage: scripts/sdd/prompt.sh implement <plan-name> <task-number>
#        scripts/sdd/prompt.sh review    <plan-name> <task-number> <base-sha> <head-sha>
#        scripts/sdd/prompt.sh final     <plan-name> <base-sha>
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
kind=${1:?kind}; plan=${2:?plan-name}; d="$root/.sdd/$plan"
[ -d "$d" ] || { echo "missing $d (run scripts/sdd/new-plan.sh first)" >&2; exit 1; }
case $kind in
implement)
  n=${3:?task}
  cat <<P
You are the implementer for one task of the vbie project ($root, branch $(git branch --show-current)).
Read and follow, in order: $root/RULES.md, $root/docs/process/implementer.md, $root/docs/process/DEVELOPMENT.md.
- Task brief: $d/task-$n-brief.md
- Shared contracts (binding): $d/shared-contracts.md
- Rulings (override the brief): the "## Rulings" section of $d/progress.md
- Write your report to: $d/task-$n-report.md
Base commit: $(git rev-parse --short HEAD). Commit locally only; never push. Do not touch docs/progress/.
Reply with the short contract from implementer.md (status, commits, test summary, concerns, report path).
P
  ;;
review)
  n=${3:?task}; base=${4:?base}; head=${5:?head}
  scripts/sdd/mkdiff.sh "$d" "$base" "$head" >/dev/null
  cat <<P
You are an independent reviewer for one task of the vbie project ($root). You did not write this code.
Follow exactly: $root/docs/process/reviewer.md (read-only; begin directly with the required output format).
- Task brief: $d/task-$n-brief.md
- Shared contracts: $d/shared-contracts.md
- Implementer report: $d/task-$n-report.md
- Diff file: $d/review-$base..$head.diff
- Rulings: the "## Rulings" section of $d/progress.md
- Project rules: $root/RULES.md
Write nothing to the repo.
P
  ;;
final)
  base=${3:?base}
  cat <<P
You are the final whole-part reviewer for plan $(cat "$d/plan-path") of vbie ($root). Read-only.
Inputs: the plan, its spec, $d/shared-contracts.md, the ledger $d/progress.md (ruled/deferred items are not findings unless shown wrong),
and the code range: git diff $base HEAD -- . ':!pnpm-lock.yaml' ':!core/Cargo.lock' ':!docs/progress' ':(exclude,glob)fixtures/golden*/**'
Focus on what per-task reviews cannot see: cross-task drift, cross-runtime parity, untrusted input end to end, layer rules, docs/ADR accuracy, CI coverage of new tests.
Run scripts/check-all.sh once and summarise. Write the full review to $d/final-review.md with: suite results; Critical/Important/Minor (file:line, what, why, fix);
carries for the final fix wave; Assessment "Ready" or "Needs fixes". Reply with the Assessment plus Critical/Important items only.
P
  ;;
*) echo "unknown kind: $kind" >&2; exit 1 ;;
esac
