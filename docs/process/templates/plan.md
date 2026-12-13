# <Phase/part> — <title>: implementation plan

Spec: docs/superpowers/specs/<spec>.md (<part>). Branch: <branch>. Local commits only.

## Global Constraints
- Toolchains and gates as in RULES.md / AGENTS.md; `scripts/check-all.sh` green per task.
- ≤ ~400 changed lines per task (excluding generated, goldens, lockfiles); files ≤ ~400 lines.
- Existing goldens byte-identical unless a Call says otherwise. No new dependency unless a Call justifies it (exact, ≥ 2 weeks old).

## Calls
<!-- Decisions this plan makes, each with a one-line reason. Numbered: "Call 1: … — because …". -->

## Contracts (shared by every task)
<!-- Exact shapes every task relies on: Rust/TS/Dart signatures, JSON command/query shapes, error codes, file paths,
     wire formats, fixture ids. Copy-paste exact; tasks must not have to guess. -->

## Review Focus
<!-- What reviewers must check hardest for this part (hostile input, undo exactness, parity, exit paths…). -->

## File Structure
<!-- New/changed files and their one-line responsibility. -->

### Task 1: <imperative title>
**Files:** <create/modify list>
**Interfaces:** <exact signatures added/changed>
**Steps:**
1. Write failing tests: `<test_name>` — <setup> → <exact expected value>; …
2. Run `<command>` → RED (<expected failure>).
3. Implement <what>.
4. Run `<command>` → GREEN; then `scripts/check-all.sh --quick` (full before commit).
**Commit:** `<type(scope): imperative summary>`
