# Handoff — vbie (state at 2026-12-14)

## What vbie is

vbie is a cross-platform interactive animation system, in the spirit of Rive.

- **Who uses it.** Designers build animations and state machines in a Figma-like web editor. Apps play the exported `.vbie` files on Web, React and Flutter.
- **How it works.** One Rust core computes everything: format, animation, state machine, hit testing, geometry. It emits a binary draw list, and each platform only replays it on its own canvas. Because of that, every runtime shows the same pixels.
- **Owner's preferences** (from the project owner, who speaks Vietnamese):
  - The code is written and maintained by AI agents, so it must stay clear, layered and easy to maintain.
  - Review is AI review plus CI; there is no human review of each change.
  - The owner wants results shown visually: HTML progress pages in Vietnamese.
  - The repo is on GitHub: `origin` = https://github.com/caodinhminhnhat230199/vibe_animation (public). Commit locally; push only when the owner asks. Commits use the personal noreply identity set in the repo's local git config, never a company email.

Full roadmap with done criteria for every phase: `docs/ROADMAP.md`; open items: `docs/BACKLOG.md`. Architecture and the original roadmap: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html`.

## Where the project stands

| Phase | Status | Record |
|---|---|---|
| P0 spike | done | ADR-0001, ADR-0002 |
| P1 format v1 + runtimes (Web, React, Flutter) + image conformance | done | ADR-0003, ADR-0004, ADR-0005, `docs/progress/2026-12-09-p1-results.html` |
| P2 editor (canvas, tools, pen, layers, design panel, SVG import, timeline, keyframes, graph easing, AI foundations) | done | ADR-0006, `docs/progress/2026-12-12-p2-results.html` |
| P3a state machine engine + runtime APIs (setBool/setNumber/fireTrigger, pointer, events) on Web, React, Flutter | done (624 Rust, 238 web, 13 React, 283 editor, 126 Flutter tests; coverage 97.7%) | ADR-0007, `docs/progress/2026-12-12-p3-progress.html` |
| P3b state machine editor (graph, inputs, transitions, listeners, events, Preview mode) | done (643 Rust, 238 web, 13 React, 324 editor, 126 Flutter tests; 96.3% `vbie-editor-core`) | ADR-0007 (`## P3b — Editor`), `docs/progress/2026-12-12-p3-progress.html` |
| **P3c masks** (alpha/luminance on every runtime + editor) + ADR + P3 results page | **next: plan ready, not started** | `docs/superpowers/plans/2026-12-14-vbie-p3c-masks.md`, spec: `docs/superpowers/specs/2026-12-12-vbie-p3-design.md` |
| P4 rig/text, P5 expansion, P6 AI agent | later | architecture spec §19 |

Proof that P3a meets its done criterion: the button fixture (`fixtures/button.vbie.json`, states idle/hover/pressed/success) runs a scripted pointer-and-trigger scenario (`fixtures/scenarios/button.json`). The draw lists are byte-identical on Rust, TS (WASM) and Dart (FFI). Both galleries play it with a "Fire success" button.

## Branches

- Work branch: **`feat/p3-interaction`**. The branches stack: `feat/p0-spike` → `feat/p1-format-v1` → `feat/p2-editor` → `feat/p3-interaction`.
- `main` is old. Nothing has been merged into it, and the owner has not decided when to merge. Continue on `feat/p3-interaction`, or a branch from it, unless the owner says otherwise.

## Get a working environment

```bash
scripts/doctor.sh --install   # checks every tool at its pinned version, adds missing cargo tools and the git hook
pnpm install
scripts/build-wasm.sh && scripts/build-editor-wasm.sh
scripts/check-all.sh --quick  # Rust tests + lints, web/editor tests
scripts/check-all.sh          # everything CI runs (coverage, FFI header, forward-compat, Flutter)
```

Pinned toolchains:

| Tool | Version | Pinned in |
|---|---|---|
| Rust | 1.100.1 | `rust-toolchain.toml` |
| Node | 24 | |
| pnpm | 11.5.1 | `package.json` |
| Flutter | 3.47.2 via fvm | `.fvmrc` |
| cbindgen | 0.29.4 | |

You also need wasm-pack and cargo-llvm-cov. Xcode is needed only for the iOS build.

Try it:
- Editor: `pnpm --filter @vbie/editor dev`.
- Web gallery: `pnpm --filter web-gallery dev`. Choose `button.vbie` and the state machine `Button`.
- Flutter gallery: `cd examples/flutter-gallery && fvm flutter run`.

Which file each agent product reads first (Codex, Gemini, Claude Code, others) and Codex sandbox notes: `docs/process/README.md` § Agent products.

## How to continue (P3c)

0. Read `RULES.md`; it binds every agent.
1. Read `docs/process/README.md`, `DEVELOPMENT.md` and `TESTING.md`; it describes the loop every phase used. Then read `editor/AGENTS.md` (interaction rules), ADR-0003/0004 (opcodes & minRuntime), ADR-0006 and ADR-0007.
2. The P3c plan (`docs/superpowers/plans/2026-12-14-vbie-p3c-masks.md`, 9 tasks) is split into briefs in `.sdd/2026-12-14-vbie-p3c-masks/`, which is git-ignored and exists on this machine (recreate with `scripts/sdd/new-plan.sh docs/superpowers/plans/2026-12-14-vbie-p3c-masks.md` if missing).
3. Do the tasks in order, 1 → 9. For each task:
   - implement with TDD;
   - run `scripts/check-all.sh`;
   - get an independent review using `docs/process/reviewer.md` on `scripts/sdd/mkdiff.sh`;
   - fix the findings;
   - log the result in the ledger;
   - update the progress page.

## Known open items

- **Not verified by any automated test** (manual checks still owed):
  - real system clipboard ⌘C/⌘V in the editor;
  - real File System Access pickers;
  - the macOS native color panel stealing focus mid-drag;
  - DPR change in the browser;
  - real-device fps (ProMotion, 120 Hz Android);
  - Impeller.
- **CI runs on GitHub** on pushes to `main` and on pull requests. The first green run was on 2026-12-14 (rust, web and flutter jobs; the Linux image goldens matched). It can also be started by hand (`workflow_dispatch`). Results: https://github.com/caodinhminhnhat230199/vibe_animation/actions. Linux may show small pixel drift, since tiny-skia's stroker uses the platform libm.
- **Known limitations** are listed per area in ADR-0006 and ADR-0007, for example:
  - multi-node rotation cannot key 360°;
  - an instant click skips the Pressed state;
  - pen hover flicker;
  - a trigger fired during a non-interruptible mix is dropped.
- **Deferred items** are listed at the end of each ADR and in the archived ledgers, `docs/process/ledgers/*.md`, under "minor (deferred)".

## Map of important files

- `AGENTS.md`: repo map, layer rules, commands and the review checklist. Every package has its own `AGENTS.md`.
- `spec/registry.json`: the format registry and the single source of truth. Edit it, then run `cargo run -p vbie-codegen`.
- `core/crates/vbie-runtime/src/state_machine/`: the state machine engine.
- `core/crates/vbie-editor-core/`: the editor document, the commands with exact undo, and the queries. This is also the API the future AI agent will use.
- `editor/src/`: the React shell. The document lives in WASM; React holds UI state only.
- `fixtures/` and `fixtures/README.md`: fixtures, goldens and scenario files. Never edit goldens by hand.
- `docs/process/`: the task workflow, implementer and reviewer instructions, and archived decision ledgers.
- `scripts/sdd/`: `mkdiff.sh` builds a review diff; `progress.py` edits a progress page.
