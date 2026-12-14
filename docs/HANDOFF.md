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
| P3a state machine engine + runtime APIs (setBool/setNumber/fireTrigger, pointer, events) on Web, React, Flutter | done | ADR-0007, `docs/progress/2026-12-12-p3-progress.html` |
| P3b state machine editor (graph, inputs, transitions, listeners, events, Preview mode) | done | ADR-0007 (`## P3b — Editor`), `docs/progress/2026-12-12-p3-progress.html` |
| P3c masks (alpha/luminance + invert on all runtimes & editor, format/draw-list v1.1) | **done** (657 Rust, 257 web, 13 React, 327 editor, 136 Flutter plugin + 7 gallery tests) | ADR-0007 (`## P3c — Masks`), `docs/progress/2026-12-14-p3-results.html` |
| P4 rig/text, P5 expansion, P6 AI agent | **next: P4 or P6 per owner** | `docs/ROADMAP.md` §3–§6 |

Proof that P3 meets its done criteria:
- Interaction: the button fixture (`fixtures/button.vbie.json`, plus the editor-authored walkthrough verified on both galleries) runs `fixtures/scenarios/button.json` (11 steps) with byte-identical draw lists across Rust, TS (WASM) and Dart (FFI), and image goldens match.
- Masks: `fixtures/masks.vbie.json` matches all 52 golden images across `vbie-raster`, `@vbie/web` (`@napi-rs/canvas`) and `vbie_flutter` (`dart:ui`) within default tolerances (plus verified at 60 fps on iOS Simulator Metal/Impeller), and pre-P3 `1.0` runtimes reject `minRuntime: 1.1` masked files cleanly.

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
- Web gallery: `pnpm --filter web-gallery dev`. Choose `button.vbie.json` (state machine `Button`) or `masks.vbie.json` (leave State machine empty).
- Flutter gallery: `cd examples/flutter-gallery && fvm flutter run`.

Which file each agent product reads first (Codex, Gemini, Claude Code, others) and Codex sandbox notes: `docs/process/README.md` § Agent products.

## How to continue (P4 or P6)

0. Read `RULES.md`; it binds every agent.
1. Read `docs/ROADMAP.md` (§3 and §6), `docs/BACKLOG.md`, `docs/process/README.md`, `DEVELOPMENT.md` and `TESTING.md`. Then read ADR-0003/0004 (registry & draw-list opcodes), ADR-0006 (`@vbie/editor`) and ADR-0007 (state machine + P3b editor + P3c masks).
2. Confirm with the owner whether the next milestone is **P6** (AI agent in the editor, whose `command_schema` / `summary` / `render_frame` / `keyed` foundations are in place) or **P4** (text + bones/rig), write the design spec + plan in `docs/superpowers/`, split tasks into `.sdd/`, and run each task through TDD, `scripts/check-all.sh`, and independent review per `docs/process/reviewer.md`.
   - Note: when shipping runtime changes to iOS Flutter, also rebuild `runtimes/flutter/ios/vbie_flutter/Frameworks/VbieFFI.xcframework` with `scripts/build-ios.sh` (as done in P3c so iOS Impeller uses the latest static core).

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
