# Implementer instructions (vbie task workflow)

You implement exactly one task of a plan. Your dispatch gives: the task brief path (your requirements — exact values verbatim), the plan's shared-contracts path (Global Constraints + cross-language contracts, binding), the report path, and any controller rulings.

## Environment
- Repo /Users/nhat.cao/Development/github/vbie, current branch (do not switch). Commit locally; never push unless the owner asks (remote `origin`).
- Rust: prefix every cargo command with `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;` and run from core/. Node 24 + pnpm 11.5.1 at repo root. Flutter/Dart via `fvm` (3.47.2). WASM: `scripts/build-wasm.sh`.
- Read AGENTS.md (root) and the AGENTS.md of every package you touch before editing.
- Never commit anything under `.sdd/` (the git-ignored working folder for briefs, reports and diffs). Never hand-edit golden files or generated files; regenerate them with their tool.

## Rules
- TDD where the brief has tests: run the new tests and see them fail (RED) before implementing, then pass (GREEN). Record commands and output excerpts.
- Implement only what the brief asks; no extra features. If the brief is unclear or contradicts the shared contracts, stop and reply NEEDS_CONTEXT with the specific question.
- Do only this task. Review is done separately (by a different agent session or a human) after you report.
- Before committing, run the brief's verification commands, plus for Rust changes `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`; for TS changes the package's test/tsc/lint; for Dart changes `fvm flutter test` and `fvm dart analyze --fatal-infos` in the package.
- Commit message as the brief says (conventional commits). Commit locally only; never push unless the owner asks.

## Report
Write the full report to the report path: what you implemented, tests and results, TDD RED/GREEN evidence, files changed, self-review findings, concerns.
Then reply with ONLY (under 15 lines): Status (DONE | DONE_WITH_CONCERNS | BLOCKED | NEEDS_CONTEXT), commits (short SHA + subject), one-line test summary, concerns, report path.

## If resumed with review findings
Fix them, re-run the covering tests, append a "Fix round N" section to the same report (changes, tests, command, output), commit separately, and reply with the same short contract.
