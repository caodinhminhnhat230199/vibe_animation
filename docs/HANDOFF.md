# Handoff — vbie (state at 2026-12-17)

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
| P3c masks (alpha/luminance + invert on all runtimes & editor, format/draw-list v1.1) | done | ADR-0007 (`## P3c — Masks`), `docs/progress/2026-12-14-p3-results.html` |
| P4a Text (format `1.2`, pure-Rust shaping, 3-runtime `setText`/`getText`, editor Text tool & inspector) | **done** | ADR-0008 (`## P4a — Text`), `docs/progress/2026-12-15-p4-results.html` |
| P4b Bones & Skin (format `1.3`, Bone hierarchy, PointsPath LBS, editor Bone tool & RigSection) | **done** | ADR-0008 (`## P4b — Bones & Skin`), `docs/progress/2026-12-15-p4-results.html` |
| P4c Constraints & IK (format `1.4`, Kahn topo solver, 1/2/N-bone IK & spatial/FollowPath constraints, `ConstraintsSection` + overlay) | **done** (16 fixture/artboard dirs, 64 PNGs, 698 Rust / 664 JS/TS / 163 Flutter tests, 96.74% core cov) | ADR-0008 (`## P4c — Constraints & IK`), `docs/progress/2026-12-15-p4-results.html` |
| P5 expansion | on demand | `docs/ROADMAP.md` §6 |
| P6 AI agent | **in progress** (Tasks 1–6 done, Task 7 walkthrough is next) | `docs/progress/2026-12-15-p6-progress.html`, `docs/superpowers/plans/2026-12-15-vbie-p6-ai-agent.md` |

Proof that P3 and P4 meet their done criteria:
- Interaction (P3a/b): the button fixture (`fixtures/button.vbie.json`, plus the editor-authored walkthrough verified on both galleries) runs `fixtures/scenarios/button.json` (11 steps) with byte-identical draw lists across Rust, TS (WASM) and Dart (FFI), and image goldens match.
- Masks (P3c): `fixtures/masks.vbie.json` matches all 52 golden images across `vbie-raster`, `@vbie/web` (`@napi-rs/canvas`) and `vbie_flutter` (`dart:ui`) within default tolerances (plus verified at 60 fps on iOS Simulator Metal/Impeller), and pre-P3 `1.0` runtimes reject `minRuntime: 1.1` masked files cleanly.
- Text (P4a): `fixtures/text.vbie.json` (format `1.2`, Vietnamese shaping/wrapping/clip + animated runs) matches across Rust, Web, and Flutter (`36‰` override in `fixtures/golden-img/overrides.json`); runtime `setText`/`getText` tested across all 3 platforms; `@vbie/editor` Text tool + `TextSection` walkthrough exported format `1.2` validated by `vbie-cli` and rendered on iOS Simulator Metal/Impeller (`docs/progress/img/p4a-*.png`).
- Rig (P4b): `fixtures/rig-skin.vbie.json` (format `1.3`, four-Bone chain, animated cubic skinned limb) passes Rust/Web/Flutter byte-identical draw-list and image conformance (`7‰` measured edge override); pre-P3 `1.0` CLI rejects it cleanly. The editor walkthrough drew two Bones, bound Skin, keyed Bone length twice and exported a 26-object `.vbie` validated by `vbie-cli`. Web and iOS Simulator Metal/Impeller screenshots are in `docs/progress/img/p4b-*.png`; they are visual checks, not real-device performance results.
- Constraints & IK (P4c): `fixtures/rig-ik.vbie.json` (format `1.4`, 94 objects with 2-bone IK + FollowPath + Skin, 3-bone FABRIK, Distance/Rotation/Transform/Scale) passes Rust/Web/Flutter byte-identical draw-list and image conformance (`6‰` measured edge override); pre-P3 `1.0` CLI rejects it cleanly. Chrome CDP walkthrough created a 2-bone arm targeting an Ellipse with `IK` + keyed strength and exported 11 objects validated as `format 1.4`; `web-gallery` (~60.8 fps) and rebuilt `VbieFFI.xcframework` on iOS Simulator Metal/Impeller (60 fps) are captured in `docs/progress/img/p4c-*.png`. Release sizes after P4: `vbie_wasm_bg.wasm` = `1,324,973 B` raw / `448,892 B` gzip, `libvbie_ffi.dylib` = `1,827,088 B`.

## Branches

- **`main`** contains P0–P4 after the local fast-forward merge of `feat/p4-text-rig`. **`feat/p6-ai-agent`** is the current branch for P6. Tasks 1–5 are complete. Push to `origin` only when explicitly requested by the owner.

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

## How to continue (P6 — AI Agent)

0. Read `RULES.md`; it binds every agent.
1. Read `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` (§8 AI agent, §20 risks), `docs/ROADMAP.md` (§4 and §6), `docs/BACKLOG.md`, `docs/process/README.md`, `DEVELOPMENT.md`, `TESTING.md`, and ADR-0006/0008.
2. **Task 3 is complete.** `@vbie/agent-gateway` provides HTTP/NDJSON, opt-in OpenAI/Anthropic/Gemini adapters, bounded requests and run metadata logs. The offline planner supports basic shapes and motion, Vietnamese text, pointer driven buttons, rig and IK, and renaming the selected layer. Fix `b4fd1c0` passed independent rereview and full `scripts/check-all.sh` on 2026-12-16 (40 gateway tests, 351 editor tests, Flutter plugin/gallery 156+7, all coverage gates). Provider tests used fake HTTP responses. [Gateway setup](../packages/agent-gateway/README.md).
3. **Task 4 is complete.** The AI Agent tab uses the local gateway's `mock` provider. It shows the draft on the canvas and timeline, previews the rendered result, and commits one Undo step on Accept. Reject and document or mode changes roll back the draft. Chrome verified Accept, Undo/Redo, Reject and the Pressed timeline of an interactive button. Independent rereview approved `e26c1ba`. [Run the editor with the gateway](../packages/agent-gateway/README.md#try-it-from-the-editor).
4. **Task 5 is complete.** `vbie mcp` exposes the shared tools through JSON-RPC over stdio. `--file` and `--save` grant fixed paths, and the document is saved only on an explicit tool call. Five spawned tests cover negotiation, edits, PNG responses, input limits, and file operations. Independent rereview approved `7913e33`. [CLI setup](../core/crates/vbie-cli/README.md).
5. **Task 6 is complete.** The real Rust WASM benchmark passed 15/15 first drafts and 1/1 missing-selection checks with zero invalid documents. The results cover the fixed offline prompts. Live providers have not been benchmarked. [Evaluation report](progress/p6-eval/eval.md).
6. Continue **Task 7, phase closeout** on `feat/p6-ai-agent`. Run the browser walkthrough through Accept, Undo, and export validation. Record the architecture and results, then follow the review and local merge steps in the [P6 plan](superpowers/plans/2026-12-15-vbie-p6-ai-agent.md).

## Known open items

- **Not verified by any automated test** (manual checks still owed):
  - real system clipboard ⌘C/⌘V in the editor;
  - real File System Access pickers;
  - the macOS native color panel stealing focus mid-drag;
  - DPR change in the browser;
  - real-device fps (ProMotion, 120 Hz Android);
  - Impeller on a real device (the P4b gallery was checked on iOS Simulator Metal/Impeller).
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
