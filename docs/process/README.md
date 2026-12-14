# How work is done in vbie

The binding rules are in `/RULES.md`. This file explains the loop. See also `DEVELOPMENT.md` (recipes per kind of change, debugging, definition of done), `TESTING.md` (test layers, running one test, goldens, manual checks) and `templates/` (plan, report, ledger).

Tools: `scripts/sdd/new-plan.sh <plan.md>` creates `.sdd/<plan>/` (briefs + ledger); `scripts/sdd/prompt.sh implement|review|final …` prints a prompt for a fresh agent session; `scripts/sdd/mkdiff.sh` builds a review diff; `scripts/sdd/progress.py` edits a progress page; `scripts/install-hooks.sh` installs the pre-commit guard.

Every phase so far (P0 to P3a) used the same loop. Agents write the code and agents review it; no human reviews each change, so the gates and the review step carry the quality.

## The loop

1. **Spec.** Each phase has a design in `docs/superpowers/specs/` that states intent, goals, non-goals, decisions ("Call: …") and how the work is split.
2. **Plan.** Each part has a plan in `docs/superpowers/plans/`. Everything before the first `### Task` heading is shared by every task:
   - Global Constraints;
   - Calls (the plan's decisions, each with a reason);
   - Contracts: exact JSON shapes, API signatures and file paths across Rust, TS and Dart;
   - Review Focus;
   - File Structure.

   Each `### Task N` section is a self-contained brief: files, exact test names and expected values, verification commands, and the commit message.
3. **Working folder.** Copy the plan into `.sdd/<plan-name>/`, which is git-ignored:
   - `shared-contracts.md`: the text before the first task;
   - `task-N-brief.md`: one file per task;
   - `progress.md`: the ledger, a running log with a `## Rulings` section.
4. **Implement one task.** The implementer follows `docs/process/implementer.md`:
   - Use TDD: show RED, then GREEN.
   - Run the gates.
   - Make one or more local commits.
   - Write a report to `.sdd/<plan>/task-N-report.md`.
5. **Review it independently.** A different agent session follows `docs/process/reviewer.md` on a diff produced by `scripts/sdd/mkdiff.sh .sdd/<plan> <base> <head>`.
   - The verdict is Approved or Needs fixes.
   - Findings are graded Critical, Important or Minor.
6. **Fix.** Critical and Important findings go back to the implementer as a fix round, with its own commit and a report section. Cheap Minors go along with it. Minors that are not worth a round now become carries to a later task or to the final fix wave.
7. **Rulings.** When a finding needs a decision, make it, write it in the ledger under `## Rulings` with its reason, and add it to `shared-contracts.md` if later tasks depend on it.
8. **Final review per part.** After the last task, one reviewer looks across the whole part: cross-task drift, parity between runtimes, untrusted input end to end, docs, CI. Its findings plus all carries become the final fix wave.
9. **Record.** Important rulings go into an ADR (`docs/adr/`). The ADR must stand alone, because `.sdd/` is not in git. Past ledgers are archived in `docs/process/ledgers/` for history.
10. **Progress page.** `docs/progress/<date>-pN-progress.html` holds a `DATA` block, edited with `PROG=docs/progress/<page> scripts/sdd/progress.py …`. Update it after every task and commit it. At the end of a phase, write a results page (see `docs/progress/2026-12-12-p2-results.html`).

## Gates (all must pass before a task is done)

`scripts/check-all.sh` runs exactly what CI runs:
- codegen up to date;
- Rust tests, clippy and fmt;
- three coverage gates (≥ 90%);
- FFI header and keep-alive table;
- forward-compat;
- both WASM builds;
- web, React and editor tests, tsc, lint and builds;
- Flutter plugin and gallery tests and analyze;
- goldens unchanged.

`scripts/check-all.sh --quick` is the inner loop.

## Rules that reviews enforced again and again

- No `unwrap`/`expect` outside tests. No panic across FFI. Untrusted input (files, clipboard, SVG, pointer floods, FFI args) is bounded in both time and memory. Hostile inputs were found in almost every phase; measure them, don't assume.
- One gesture is one undo step. Every exit path of a drag closes its transaction: pointer up, cancel, blur, a second pointer, unmount. See `editor/AGENTS.md`.
- Runtimes behave identically. Any behaviour rule added to one runtime (web, React, Flutter) must be checked on the others.
- Goldens change only through their tools and only on purpose. Existing goldens stay byte-identical unless a ruling says otherwise.
- Keep files to about 400 lines or fewer, and tasks to about 400 changed lines. Several tasks overran; split them when you can.
- Never kill processes you did not start. Pick another port instead.

## Agent products

Every product reads the same files; only the entry point differs. `RULES.md` binds all of them.

| Product | Entry point | Loads automatically |
|---|---|---|
| Codex CLI | `AGENTS.md` | root `AGENTS.md` plus the `AGENTS.md` of each folder down to where it runs. It does not follow links, so it must open `RULES.md` and `docs/HANDOFF.md` itself; the root file says so and carries the hard limits in short form. |
| Gemini CLI | `GEMINI.md` + `.gemini/settings.json` | `GEMINI.md` (which imports `RULES.md` and `docs/HANDOFF.md`) and every `AGENTS.md` |
| Claude Code | `CLAUDE.md` (a symlink to `AGENTS.md`) | root `AGENTS.md` plus nested ones when it reads files there; like Codex, it opens `RULES.md` itself |
| Others (Cursor, Copilot, …) | `AGENTS.md` | depends on the product; point it at `RULES.md` first |

Codex notes:
- Start it in the repo root (`codex`) and trust the folder when asked, so it runs in the `workspace-write` sandbox.
- That sandbox has no network. `pnpm install`, the first `cargo` fetch and `fvm install` need it: run them outside Codex, or start Codex with `-c sandbox_workspace_write.network_access=true`. Tools that write outside the repo (`~/.cargo`, the pub cache) may also be blocked; `scripts/doctor.sh --install` outside the sandbox sets them up once.
- A fresh reviewer session (loop step 5): `scripts/sdd/prompt.sh review <plan> <n> <base> <head> | codex exec -s workspace-write -`. The same works for `implement` and `final`.
