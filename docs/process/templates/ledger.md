# Ledger — plan: {{PLAN}}

Branch {{BRANCH}} (base {{BASE}}). Local commits only. Progress page: docs/progress/<phase>-progress.html (update after every task: `PROG=<page> scripts/sdd/progress.py …`).

## Rulings
<!-- One line each: "Ruling: <decision> — <reason> — cost: <what it gives up>". Rulings override task briefs.
     Add rulings later tasks depend on to shared-contracts.md too; move long-lived ones into an ADR at the end. -->
- Ruling: plan Calls accepted as written.
- Ruling: reviewer reports with Spec ✅ and zero Critical/Important but no Assessment line count as Approved.

## Progress
<!-- Append-only log. Typical lines:
- Task N: dispatched (base <sha>)
- Task N: implementer DONE|DONE_WITH_CONCERNS (<sha>), <test summary>, <concerns> → review
- Task N: review Needs fixes (<Important items>) → fix round 1
- Task N: fix round 1 (<n> addressed; commits <a>..<b>)
- Task N: complete (commits <base>..<head>)
- Task N: carry → Task M / final wave: <item>
- Task N: minor (deferred): <item>
-->
