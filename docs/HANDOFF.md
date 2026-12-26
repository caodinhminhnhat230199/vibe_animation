# Handoff — vbie (state at 2026-12-26)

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

## The agent has the hand tools (2026-12-26)

- **New shared tools** for the AI Agent and `vbie mcp`: `place_icon`, `draw_line`, `arrange_nodes`, `copy_style`. The agent
  also applies the user's saved motions (`apply_saved_motion`) and is taught text on a path.
- Design: the last section of [ADR-0019](adr/0019-agent-drawing-styles-and-questions.md).
- Tried live with Claude Sonnet 5.6: a badge (icon, arrow, saved motion, text on a path) and a bird (mirrored wing). It did not
  call `copy_style` by itself. The other models are covered only by scripted runs.

## Advanced drawing and motion tools (2026-12-26)

- **By hand, no AI.** Brush, pixel art, repeat, motion blur, rig a picture, weight painting, motion path handles, saved
  motions, an icon library, and text along the path of a shape.
- **Format 1.11** adds `textPathId` and `textPathOffset` to Text ([ADR-0023](adr/0023-text-on-a-path.md)). A file that uses
  them needs a runtime with 1.11; other files stay as they were.
- Design: the last section of [ADR-0006](adr/0006-editor.md). Pictures and open points:
  [results page](progress/2026-12-26-advanced-drawing-tools-results.html).
- Tried in Chrome only.

## Basic drawing tools (2026-12-26)

- **By hand, no AI.** Place PNG and JPEG pictures (menu, drop, paste), line and arrow tools, flip, select all, stacking
  order, copy and paste style, and a color picker on the canvas. The document format did not change.
- Design: the "Basic drawing tools" section of [ADR-0006](adr/0006-editor.md). Pictures and open points:
  [results page](progress/2026-12-26-basic-drawing-tools-results.html).
- Tried in Chrome only.

## Motions, constraint handles, steering, My style and sound (2026-12-25)

- **By hand.** A Motion panel with ready-made motions, a shortcut sheet (`?`), a first-run guide, canvas handles for a
  constraint's distance, path offset and angle, and a sound file for an exported MP4.
- **AI Agent.** The user can write to it while it draws, Stop keeps the draft, My style goes with each request, and every
  tool works on the open artboard.
- Design: [ADR-0022](adr/0022-steering-style-motions-and-sound.md). Pictures and open points:
  [results page](progress/2026-12-25-editor-agent-polish-results.html). The document format did not change.
- Not tried yet: steering and My style with a real model, and sound outside Chrome on macOS.

## Agent gateway on Windows (2026-12-25)

- The editor shows Windows users a PowerShell command that installs the agent gateway (`install/install.ps1`), and the
  gateway starts Claude Code, Codex and Antigravity there. Design: the Windows part of
  [ADR-0018](adr/0018-local-agent-clis.md).
- The `windows` CI job runs the installer. Nobody has signed in to an account or made a drawing on Windows yet.
- Not covered: building the repo on Windows (use WSL, untried) and the Flutter plugin for Windows apps.

## Sharing, templates, personal numbers and variants (2026-12-25)

- **Share.** The editor writes MP4, GIF and a link, all in the browser. Design:
  [ADR-0021](adr/0021-sharing-templates-and-variants.md). A video or GIF plays every state of a state machine, or all
  animations one after another, unless the user picks one.
- **Templates.** 19 documents to start from (`node scripts/build-templates.mjs`).
- **Personal numbers.** Format 1.10 counts text and float properties up to a ViewModel value, and every runtime exports
  the current pose as a PNG. Design: [ADR-0020](adr/0020-counted-numbers-and-snapshots.md).
- **Variants.** The AI Agent asks whether to make 1, 2 or 3 variants of something new; the user picks one in the chat.
- Pictures and open points: [results page](progress/2026-12-25-share-templates-variants-results.html).
- Variants were verified live with Claude Sonnet 5.6 only. Links reach other people only once the editor is hosted; the Share
  dialog says so on a local editor.
- Line coverage is 94.10% aggregate, 93.34% in `vbie-editor-core`, 93.05% in `vbie-runtime`.

## Agent drawing styles and chat (2026-12-24)

The AI Agent draws pixel art (`draw_pixels`) and hand-drawn lines (`brush_stroke`), its prompt teaches how to draw in
each style, and it asks the user in the chat (`ask_user`) when a choice is theirs. An answer in words is shown as a
reply instead of a failed run. Design: [ADR-0019](adr/0019-agent-drawing-styles-and-questions.md); pictures and open
points: [results page](progress/2026-12-24-agent-styles-results.html).

- Verified live in the editor with Claude Sonnet 5.6. DeepSeek, Codex and Antigravity are covered only by fake-model tests.
- Watercolor and oil painting are deferred: they need an image model.
- Every gate of `scripts/check-all.sh` passed. Line coverage is 93.98% aggregate, 93.34% in `vbie-editor-core`, 92.61% in
  `vbie-runtime`. The three style briefs in the quality suite have not been run with a live model.

## Editor performance and structure (2026-12-24)

Dragging and playback stay smooth at 1000 layers, a hidden layer keeps its opacity across reloads, `App.tsx` is
split into hooks, and `editor/e2e` drives the production build in Chrome. Numbers and open points are on the
[results page](progress/2026-12-24-editor-performance-results.html).

## V4 output quality (complete, 2026-12-21)

The [V4 tracker](AGENT-V4.md) has all 17 items complete. The [results page](progress/2026-12-21-v4-agent-results.html)
covers the Q12 trajectory review and Q2 filtering across the reference raster, Web, and Flutter. Q2 follows
the single-level mip ruling in [ADR-0004](adr/0004-draw-list-v1.md#q2--sampling-minified-images). Full
`scripts/check-all.sh` passed. Rust line coverage is 93.82% aggregate, 92.99% in `vbie-editor-core`, and
92.61% in `vbie-runtime`. Live CLI quality evaluation (`VBIE_EVAL_LIVE`) remains opt-in and was not run.

## Current work: local agent CLIs (2026-12-20)

The AI Agent can now use the Claude, ChatGPT or Gemini account a member is signed in to on their computer. It
runs Claude Code, Codex or Antigravity through the local gateway, over a per-run MCP endpoint, with no API key.
9Router was removed. AI Settings shows the one Terminal command that installs the gateway, then Install,
Sign in and Use buttons for each app. Design and security rules are in [ADR-0018](adr/0018-local-agent-clis.md).

- Verified live on the owner's Mac: Claude, Codex and Antigravity (`agy` 1.6.1 MCP tool-call path) runs, and the editor card and a Claude draft in the browser.
- Still open: run `install.sh` end to end on a clean Mac from a hosted editor, and test it in Safari. Windows: see the section above.

## V3 agent capabilities

`docs/AGENT-V3.md` tracks the V3 program (engine and agent capabilities for prompt-to-animation). Every model that
picks this up starts there: it lists each item with its acceptance, status, commits and an append-only log.

State on 2026-12-19: every V3 row is done. Phase 1 added agent tools, prompt recipes, the hard-brief eval and the
hand-built padlock fixture (`fixtures/lock-toggle.vbie.json`). Phase 2 added format 1.9 (ADR-0017: host and input
speed, settling springs, component clocks) and baked agent tools that need no format change: `morph_path`,
`repeat_node`, `particle_burst`, `follow_through`, `motion_blur`, `sheen`, wiggle/flicker presets, and a
"Video timing" line read from attached videos. The rulings for each choice are in the tracker log. `scripts/check-all.sh`
passes; core line coverage is 93.77% (editor-core 92.92%, runtime 92.53%).

Still open:
- The live hard-brief eval needs the owner's DeepSeek key:
  `DEEPSEEK_API_KEY=... pnpm --filter @vbie/agent-gateway eval:hard`. It has not been run with a real model.
- Nothing from V3 is pushed; push only when the owner asks.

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
| P5 expansion | on demand (format `1.5` Blur/Glow delivered early) | `docs/ROADMAP.md` §6, ADR-0011 |
| P6 AI agent & P6+ upgrade | **done** (20 shared Rust tools, vision render review, SVG + raster trace/parts, spacious resizable chat UI) | ADR-0009, ADR-0010, `docs/progress/2026-12-15-p6-progress.html` |

Proof that P3 and P4 meet their done criteria:
- Interaction (P3a/b): the button fixture (`fixtures/button.vbie.json`, plus the editor-authored walkthrough verified on both galleries) runs `fixtures/scenarios/button.json` (11 steps) with byte-identical draw lists across Rust, TS (WASM) and Dart (FFI), and image goldens match.
- Masks (P3c): `fixtures/masks.vbie.json` matches all 52 golden images across `vbie-raster`, `@vbie/web` (`@napi-rs/canvas`) and `vbie_flutter` (`dart:ui`) within default tolerances (plus verified at 60 fps on iOS Simulator Metal/Impeller), and pre-P3 `1.0` runtimes reject `minRuntime: 1.1` masked files cleanly.
- Text (P4a): `fixtures/text.vbie.json` (format `1.2`, Vietnamese shaping/wrapping/clip + animated runs) matches across Rust, Web, and Flutter (`36‰` override in `fixtures/golden-img/overrides.json`); runtime `setText`/`getText` tested across all 3 platforms; `@vbie/editor` Text tool + `TextSection` walkthrough exported format `1.2` validated by `vbie-cli` and rendered on iOS Simulator Metal/Impeller (`docs/progress/img/p4a-*.png`).
- Rig (P4b): `fixtures/rig-skin.vbie.json` (format `1.3`, four-Bone chain, animated cubic skinned limb) passes Rust/Web/Flutter byte-identical draw-list and image conformance (`7‰` measured edge override); pre-P3 `1.0` CLI rejects it cleanly. The editor walkthrough drew two Bones, bound Skin, keyed Bone length twice and exported a 26-object `.vbie` validated by `vbie-cli`. Web and iOS Simulator Metal/Impeller screenshots are in `docs/progress/img/p4b-*.png`; they are visual checks, not real-device performance results.
- Constraints & IK (P4c): `fixtures/rig-ik.vbie.json` (format `1.4`, 94 objects with 2-bone IK + FollowPath + Skin, 3-bone FABRIK, Distance/Rotation/Transform/Scale) passes Rust/Web/Flutter byte-identical draw-list and image conformance (`6‰` measured edge override); pre-P3 `1.0` CLI rejects it cleanly. Chrome CDP walkthrough created a 2-bone arm targeting an Ellipse with `IK` + keyed strength and exported 11 objects validated as `format 1.4`; `web-gallery` (~60.8 fps) and rebuilt `VbieFFI.xcframework` on iOS Simulator Metal/Impeller (60 fps) are captured in `docs/progress/img/p4c-*.png`. Release sizes after P4: `vbie_wasm_bg.wasm` = `1,324,973 B` raw / `448,892 B` gzip, `libvbie_ffi.dylib` = `1,827,088 B`.

## Branches

- **`main`** contains P0–P4 and P6 after the local fast-forward of `feat/p6-ai-agent`. Push to `origin` only when explicitly requested by the owner.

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
- AI Agent + Editor (one command): `pnpm dev:ai` (builds gateway/WASM if needed and starts both `@vbie/agent-gateway` on `127.0.0.1:8787` and `@vbie/editor` on `localhost:5173`; open **AI Settings** to enter your own DeepSeek API key).
- Editor only: `pnpm --filter @vbie/editor dev`.
- Web gallery: `pnpm --filter web-gallery dev`. Choose `button.vbie.json` (state machine `Button`) or `masks.vbie.json` (leave State machine empty).
- Flutter gallery: `cd examples/flutter-gallery && fvm flutter run`.

Which file each agent product reads first (Codex, Gemini, Claude Code, others) and Codex sandbox notes: `docs/process/README.md` § Agent products.

## How to continue

- V2 is complete on `main` (`7a6dffe`): all 32 tasks in the [V2 tracker](ENHANCEMENTS.md) are done and `scripts/check-all.sh` passes. The [results page](progress/2026-12-19-v2-enhancements-results.html) lists verification and the remaining open items: phone fps measurements (ADR-0002; use the 10/50-player grids) and minor review follow-ups (CI lint for the `vbie-gpu` `hardware` feature, rotated Figma rectangles/ellipses sized from the bounding box, HUD counting rules duplicated in TypeScript).
- P6 is complete. The Chrome walkthrough covered the preview strip, Accept, single-step Undo and Redo, Reject, and export validation. The exported Pulse animation was valid format `1.0` and rendered different frames at 0 and 0.5 seconds. [P6 results](progress/2026-12-15-p6-results.html).
- The editor also supports user-supplied DeepSeek API keys (BYOK) via **AI Settings** (and inline quick-key setup), with **DeepSeek Flash** for visual references and **DeepSeek V4 Pro** for text. [DeepSeek setup](../packages/agent-gateway/README.md#try-deepseek-from-the-editor) and [ADR-0010](adr/0010-deepseek-editor-references.md).
- DeepSeek Flash receives up to six `640px`/`131,072px` rendered draft previews per run by default (`VBIE_AI_DRAFT_REVIEW_LIMIT`, 1–12; latest two images retained in context) and is automatically nudged to run visual inspection + `validate` before finishing. Users configure `reasoningEffort` (`none`/`low`/`high`/`max`), Flash `renderReview`, `autoApply`, and the loopback gateway URL (+ `/v1/agent/status` check) in **AI Settings** (`AgentSettingsDialog`), or start gateway + editor together with `pnpm dev:ai`. OpenAI, Anthropic and Gemini on `/v1/agent/run` remain gateway opt-in via `VBIE_AI_LIVE_ENABLED=1` and `VBIE_AI_RENDER_REVIEW=1`.
- The AI Agent workspace is a spacious resizable chat panel (`420px` default, `320–680px` drag resize, persistent multi-turn conversation history via `localStorage` + context forwarding to DeepSeek, multi-image paste/drop up to 5 frames, live scrollable `Step history` preserved on failure, **Clear**, and `⌘/Ctrl+Enter`). Browser playback uses GPU-accelerated `Canvas2D` Blur/Glow filters (`applyEffectGpu`) and `EditorCore.docRevision` so 60fps animation runs without per-frame WASM tree/prop re-queries.
- Authoring tools now include `import_svg` (editable named vector groups in 1 Undo step) plus local-still-image `trace_reference` (flat-color vector tracing) and `import_reference_parts` (transparent PNG layers parented under pivot `Bone`s), also exposed via Toolbar **Import artwork**. **Insert → Import PSD layers…** brings in already separated artwork, one `Image` and `Bone` per layer ([ADR-0006](adr/0006-editor.md#psd-layer-import-2026-12-24)). It was tested with files written by `psd-tools`; a real See-through or Photoshop file is still owed.
- Format `1.5` (`ADR-0011`) adds hardware/raster parity `effectMode` (`none` / `blur` / `glow`), `effectRadius` (`0..32`), and `effectColor` (`#AARRGGBB`) on `Group`, `Bone`, `Shape`, `Image`, and `Text` across Rust, Web, Flutter, and Editor (`LayerEffect`), preserving ancestor clips and `minRuntime: 1.5` forward-compatibility.
- Run the [offline editor gateway](../packages/agent-gateway/README.md#try-it-from-the-editor), the [evaluation suite](../packages/agent-gateway/README.md#first-draft-evaluation) or the [MCP host](../core/crates/vbie-cli/README.md). Provider adapters were checked with fake HTTP. A live benchmark, multi-provider browser BYOK selector, and hosted gateway need owner decisions.
- P5 starts when a product requires an expansion workstream. Read [Roadmap](ROADMAP.md) and [Backlog](BACKLOG.md) before choosing work.
- **V2 Enhancement & Optimization Program (multi-agent):** All 35 post-P6 enhancements (`E-01`–`E-35`) are tracked with exclusive write-scope locks in [ENHANCEMENTS.md](ENHANCEMENTS.md), detailed across 6 waves / 32 tasks in [2026-12-17-vbie-enhancements-plan.md](superpowers/plans/2026-12-17-vbie-enhancements-plan.md), and visualized in [2026-12-17-v2-enhancements-progress.html](progress/2026-12-17-v2-enhancements-progress.html). Always claim a task in `docs/ENHANCEMENTS.md` §4 before starting work.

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
- `core/crates/vbie-editor-core/`: the editor document, the commands with exact undo, and the queries. The browser agent and MCP host use its shared tool layer.
- `editor/src/`: the React shell. The document lives in WASM; React holds UI state only.
- `fixtures/` and `fixtures/README.md`: fixtures, goldens and scenario files. Never edit goldens by hand.
- `docs/process/`: the task workflow, implementer and reviewer instructions, and archived decision ledgers.
- `scripts/sdd/`: `mkdiff.sh` builds a review diff; `progress.py` edits a progress page.
