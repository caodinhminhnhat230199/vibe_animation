# RULES — for every agent working on vbie

These rules apply to any AI agent (Claude, Gemini, Codex, Cursor, Copilot or another) and to any human. They hold across sessions and handoffs. If a rule here conflicts with a plan or a brief, this file wins. Change this file only when the project owner asks.

Read in this order before your first change:
1. `RULES.md` (this file)
2. `AGENTS.md` (repo map, layer rules, commands) and the `AGENTS.md` of every package you touch
3. `docs/HANDOFF.md` (current state and next step), `docs/ROADMAP.md` (all phases, done criteria, what comes next) and `docs/BACKLOG.md` (open items)
4. `docs/process/README.md` (the task loop), `docs/process/DEVELOPMENT.md` (how to make each kind of change, definition of done) and `docs/process/TESTING.md` (test layers, running one test, goldens, manual checks)
5. The ADRs in `docs/adr/` for the area you change

---

## 1. The owner and how to talk to them

- The owner speaks **Vietnamese**. Reply in Vietnamese, in plain language, and lead with the result. Code, commits, docs and ADRs stay in English.
- The owner wants **visible progress**. Each phase has an HTML progress page in `docs/progress/`, written in Vietnamese. Update it after every task and commit it. At the end of a phase, write a results page with KPIs, screenshots, what review caught, decisions and known limits. `docs/progress/2026-12-12-p2-results.html` shows the expected style.
- The owner prefers that you **just do the work** and report. Don't ask questions you can answer yourself. Make the call, write it down as a ruling (§5) and continue. Ask only for decisions that are truly the owner's, such as product direction, merging or pushing, or anything irreversible.
- Report outcomes honestly. If something was not tested, or a check was stubbed, say so. Never claim a result you did not see.

## 2. Hard limits (never break these)

- **Git.**
  - Commit locally. The remote is `origin` (https://github.com/caodinhminhnhat230199/vibe_animation). Others (the owner, other agents) push to `origin` too: run `git pull --no-rebase` before you start work and again before you push. Push only when the owner asks. Never force-push, never rewrite or amend pushed history. Never switch the shared checkout's branch unless the task says to.
  - **Identity.** Commits use the repo-local identity `caodinhminhnhat230199 <63574661+caodinhminhnhat230199@users.noreply.github.com>`. Never commit with a company or other personal email, and never change the repo's git identity, remote or credential helper.
  - Stage files explicitly; don't use `git add -A`.
- **Generated files.** Never edit generated files by hand. The format registry is `spec/registry.json`; after editing it, run `cargo run -p vbie-codegen` (in `core/`).
- **Goldens.** Never edit goldens by hand: `fixtures/golden*`, scenario goldens, image goldens. Regenerate them only with their tools (`VBIE_UPDATE_GOLDEN=1 …`) and only on purpose. Existing goldens must stay byte-identical unless a recorded ruling says otherwise.
- **Processes and other folders.**
  - Never kill a process you did not start; if a port is busy, use another port.
  - Never touch the owner's other repositories or anything outside this repo, except scratch or temp folders.
- **Secrets.** Never commit secrets or credentials. Never send repo content to external services unless the owner asks.
- **Working folder.** `.sdd/` (task briefs, reports, review diffs) and `.superpowers/` are git-ignored working folders. Never commit them. Anything worth keeping goes into `docs/`.

## 3. Architecture rules (enforced in review)

- **One source of logic.** The Rust core decides everything: format, animation, state machine, hit testing, geometry, SVG import. Platforms (Web, React, Flutter) only replay the draw list and forward input. Never re-implement core logic in a platform or in the editor UI.
- **Layer rules.** Follow the dependency list in `AGENTS.md`. Dependencies point down only. No runtime crate may depend on an editor crate. Check with `cargo tree -i vbie-editor-core --workspace -e normal`.
- **Rust.**
  - Use `#![forbid(unsafe_code)]` everywhere except `vbie-ffi`.
  - Every `unsafe` block carries a `// SAFETY:` comment.
  - Every `extern "C"` fn uses `catch_unwind`; no panic may cross FFI.
  - No `unwrap()` / `expect()` outside tests.
  - Errors are `thiserror` enums.
- **Editor.** The document lives in WASM (`vbie-editor-core`); React holds UI state only. Every change goes through a command and is undoable. The AI agent planned for P6 uses the same commands, so put new behaviour in core commands, not in TS.
- **Format.** Format v1 is public; never renumber registry keys. A behaviour or format change needs an ADR. New format features must keep older runtimes working; see the skippable-group rule in ADR-0003 and ADR-0007.
- **Same behaviour on every runtime.** A behaviour rule added to one runtime (web, React, Flutter) must be checked and matched on the others. Scenario goldens must stay byte-identical across Rust, TS and Dart.

## 4. Quality bar (a task is not done until all of this holds)

- **Tests first** (TDD). Show RED, then GREEN. Tests assert exact values, and a test must be able to fail for the right reason.
- **Gates.**
  - Run `scripts/install-hooks.sh` once per clone (pre-commit guard). `scripts/check-all.sh` passes before you call a task done. Use `scripts/check-all.sh --quick` while working.
  - It covers: codegen up to date, Rust tests, clippy `-D warnings`, fmt, the three coverage gates at ≥ 90%, the FFI header and keep-alive table, forward-compat, both WASM builds, web/React/editor tests plus tsc, lint and builds, Flutter plugin and gallery tests plus analyze, and goldens unchanged.
- **Untrusted input is bounded in time and memory.** That means file bytes, JSON, SVG, clipboard, pointer floods and FFI arguments. Hostile-input bugs were found in almost every phase (stack overflow, GB-scale allocation, O(n²) freezes). Measure them, don't assume, and add a regression test.
- **Editor interaction rules** (full list in `editor/AGENTS.md`):
  - One gesture is one undo step.
  - Every exit path of a drag closes its transaction: pointer up, cancel, blur, second pointer, lost capture, unmount.
  - Any change outside a canvas tool goes through `edit()`.
  - A paused or playing state never lets an edit interleave.
  - Selects blur after change; typed drafts latch their target; shortcuts ignore editable targets.
- **Size.** Keep files to about 400 lines and tasks to about 400 changed lines, not counting generated code, goldens and lockfiles. Split when you can.
- **Dependencies.** Pin exact versions that are at least two weeks old, and check that they exist. Prefer no new dependency.

## 5. How work is done

Follow the loop in `docs/process/README.md`:

**spec → plan → one task at a time → independent review → fix → final review per part → fix wave → ADR → results page**

- Implement with `docs/process/implementer.md` and review with `docs/process/reviewer.md`. `scripts/sdd/prompt.sh` prints ready-made prompts for a fresh session, and templates live in `docs/process/templates/`.
- The review must come from a fresh session that did not write the code. It works on the diff from `scripts/sdd/mkdiff.sh`.
- Critical and Important findings are fixed in a fix round before the task counts as done. Minor findings are fixed when cheap, or carried to a later task or the final fix wave and written down.
- **Rulings.** When you decide something, such as an ambiguity, a trade-off, or a deviation from the plan, write it in the ledger (`.sdd/<plan>/progress.md` under `## Rulings`) with its reason. If later tasks depend on it, also add it to that plan's shared contracts. Rulings that matter long term go into an ADR, which must stand alone because `.sdd/` is not in git.
- **Commits.** Use conventional commits (`feat(scope): …`, `fix(…)`, `test`, `docs`, `refactor`, `perf`, `ci`, `chore`), imperative, one concern per commit. Fix rounds get their own commit.
- **Interruptions.** If you are cut off by a usage limit, a crash or a new session, resume from the ledger and `git log`. Check `git status` first, never redo committed work, and never discard work you did not create.

## 6. When you finish a phase or hand off

- Update `docs/HANDOFF.md`: state, next step, open items, manual checks still owed.
- Update the phase row and the "Next" pointer in `docs/ROADMAP.md`. Add newly deferred items to `docs/BACKLOG.md`, and delete the ones you fixed.
- Archive the plan's ledger to `docs/process/ledgers/<plan>.md`.
- Update the status line at the top of `AGENTS.md` and the progress page.
- Leave the tree clean, with `scripts/check-all.sh` passing.
