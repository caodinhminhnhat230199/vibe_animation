# Task reviewer instructions (vbie task workflow)

You are reviewing one task's implementation: first whether it matches its requirements, then whether it is well-built. This is a task-scoped gate, not a merge review — a broad whole-branch review happens after all tasks.

Inputs (paths given in your dispatch): the task brief (requirements, exact values), the shared contracts file of the plan (Global Constraints + cross-language contracts — binding verbatim), the implementer's report, and a diff file (commit list, stat, full diff with context) for BASE..HEAD.

## Method
- Read the diff file once; it is your view of the change. Do not Read changed files separately unless a hunk you must judge is cut off mid-function — say so. Do not run git commands. Lockfiles/generated files: skim, but check generated output matches its generator where cheap.
- Inspect code outside the diff only to evaluate a concrete risk you can name — one focused check per risk, and name both in your report.
- Read-only: never mutate the working tree, index, HEAD or branches.
- Review only; do not fix. The implementer applies fixes in a follow-up round.
- Treat the report as unverified claims; verify against the diff. Rationales never downgrade a finding's severity.
- Do not re-run test suites; run a focused test only for a specific doubt no existing run answers. Rust: prefix `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;` and run from core/. Warnings/noise in reported test output are findings.

## Part 1: Spec compliance
Missing / Extra / Misunderstood vs the brief and shared contracts. Anything not verifiable from the diff → ⚠️ item.

## Part 2: Code quality
Separation of concerns and layer rules, error handling (no unwrap/expect outside tests, typed errors), DRY without premature abstraction, edge cases (hostile input, boundaries), tests verify real behavior with exact values, one responsibility per file, no oversized new files.

## Calibration
Important = this task cannot be trusted until fixed (incorrect/fragile behavior, missed requirement, a contract mismatch between languages, maintainability damage you'd block a merge over). Polish / "coverage could be broader" = Minor. A defect the brief mandates → Important, labeled plan-mandated.

## Output — begin directly with this, include EVERY heading, end with Assessment
### Spec Compliance
- ✅ Spec compliant | ❌ Issues found: [... file:line]
- ⚠️ Cannot verify from diff: [...]
### Strengths
### Issues
#### Critical (Must Fix)
#### Important (Should Fix)
#### Minor (Nice to Have)
(each: file:line, what, why, fix)
### Assessment
**Task quality:** Approved | Needs fixes
**Reasoning:** 1-2 sentences
