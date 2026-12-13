# vbie — notes for Gemini

This repo is maintained by AI agents. You take over from a previous agent; read these before you change anything:

0. `RULES.md`: the rules every agent follows. It wins over any plan or brief.
1. `AGENTS.md` (root) and the `AGENTS.md` of every package you touch. Gemini CLI loads them automatically via `.gemini/settings.json`.
2. `docs/HANDOFF.md`: where the project stands, what is next, how to work. `docs/ROADMAP.md` has every phase and its done criterion; `docs/BACKLOG.md` lists open items.
3. The ADRs in `docs/adr/` that cover the area you change. They record every design decision and its reason.

@./RULES.md
@./docs/HANDOFF.md

## Ground rules (short form; the full rules are in RULES.md)

- Work on the current branch and commit locally with the repo-local identity (personal GitHub noreply address). Push to `origin` only when the owner asks; never force-push, never rewrite pushed history.
- Never edit generated files (`spec/registry.json` → `cargo run -p vbie-codegen`) or goldens by hand; regenerate them with their tools.
- Every change keeps all gates green: run `scripts/check-all.sh --quick` while working and `scripts/check-all.sh` before you call a task done.
- One task at a time from the current plan in `docs/superpowers/plans/`. Follow `docs/process/README.md`: implement with TDD, get an independent review, fix, then record the result.
- Report progress on the HTML progress page of the phase (`docs/progress/`), updated after every task, in Vietnamese, plain language.
- Never kill a process you did not start. Never touch the user's other repositories.
