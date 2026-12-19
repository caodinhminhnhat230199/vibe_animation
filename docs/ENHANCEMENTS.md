# vbie — Enhancement & Optimization Tracker (V2 Program)

Single source of truth for tracking all **35 product, UX, AI agent, engine, rendering, and DevX enhancements (`E-01`–`E-35`)** identified in the Staff Designer + Senior Dev audit (2026-12-17).

- **Detailed Implementation Plan:** [`docs/superpowers/plans/2026-12-17-vbie-enhancements-plan.md`](superpowers/plans/2026-12-17-vbie-enhancements-plan.md)
- **Visual Progress Page (Vietnamese):** [`docs/progress/2026-12-17-v2-enhancements-progress.html`](progress/2026-12-17-v2-enhancements-progress.html)
- **Close-out review:** [V2 results and open acceptance checks](progress/2026-12-19-v2-enhancements-results.html).
- **Binding Repo Rules:** [`RULES.md`](../RULES.md) · [`AGENTS.md`](../AGENTS.md) · [`docs/process/README.md`](process/README.md)

---

## 1. Multi-Agent Coordination & Locking Protocol

Multiple AI coding agents (Claude Code, Gemini CLI, Codex, Antigravity, Cursor) work on this repository concurrently. Every agent **MUST** follow these rules before touching code:

### 1.1 Claiming & Isolation
1. **Sync first:** run `git pull --no-rebase` on `main` and read this file (`docs/ENHANCEMENTS.md`) + the relevant task in `docs/superpowers/plans/2026-12-17-vbie-enhancements-plan.md`.
2. **Pick only unblocked `todo` tasks:** verify every task in `Depends On` is `done` and merged to `main`.
3. **Verify zero write-scope collision:** never start a task whose `Exclusive Write Scope` overlaps with any currently `claimed` / `doing` / `review` / `fix` task (see §1.2).
4. **Claim atomically before coding:**
   - Update the task row in **§4 Task Execution & Lock Board** (`Status: doing`, `Claimed By: <agent-name/session-id>`, `Branch: feat/enh-w<W>-t<N>`, `Updated: YYYY-MM-DD`).
   - Commit the claim alone on `main` (`chore(tracking): claim T-<N> by <agent>`) OR coordinate via the owner's branch/worktree runner so other agents immediately see the lock.
   - Use an isolated git worktree for parallel execution:
     ```bash
     git worktree add ../vbie-t<N> -b feat/enh-w<W>-t<N> main
     ```
5. **Stale Lock Recovery:** if a `doing` lock has no commit activity and is older than **24 hours** (or the owner confirms the agent crashed), another agent may mark it `abandoned`, inspect the branch/worktree, and re-claim cleanly without discarding uncommitted work.

### 1.2 High-Contention Files (Serialized Access Only)
Never let two active tasks edit any of the files below at the same time. Tasks touching these files are explicitly sequenced in the Wave DAG:
- **Format & Codegen:** `spec/registry.json` + all generated Rust/TS/Dart schema files (`cargo run -p vbie-codegen`)
- **Core Command/Tool Surface:** `core/crates/vbie-editor-core/src/command.rs`, `core/crates/vbie-editor-core/src/tools/schema.rs`, `core/crates/vbie-editor-core/src/tools/mod.rs`
- **WASM / TS Bridge:** `core/crates/vbie-editor-wasm/src/lib.rs`, `editor/src/core/editor-core.ts`, `editor/src/core/types.ts`
- **Editor Shell Wiring:** `editor/src/app/App.tsx`, `editor/src/app/theme.css`
- **Tracking Docs:** `docs/ENHANCEMENTS.md`, `docs/progress/2026-12-17-v2-enhancements-progress.html` (update only at Claim and Merge/Done, never mid-feature branch unless rebasing on `main`).

### 1.3 Task Completion & Independent Review Gate
A task moves to `done` **only when all 5 checks pass**:
1. TDD tests added (RED → GREEN) covering happy paths, edge cases, and hostile-input bounds.
2. `scripts/check-all.sh` passes completely (Rust tests/clippy/fmt/≥90% coverage, both WASM builds, Web/React/Editor/Gateway tests + tsc + lint + build, Flutter tests + analyze, goldens untouched unless explicitly authorized by a Call).
3. Fresh independent reviewer session returns `Approved` (zero unresolved Critical/Important findings) using `scripts/sdd/mkdiff.sh`.
4. Merged locally into `main` (fast-forward or clean merge; **NEVER push to `origin` unless the owner explicitly asks**).
5. Both `docs/ENHANCEMENTS.md` (§2, §3, §4) and `docs/progress/2026-12-17-v2-enhancements-progress.html` are updated with the commit SHA(s) and short outcome note.

---

## 2. Program Progress Summary

| Wave | Theme | Enhancements | Tasks | Done | Status |
|---|---|---:|---:|---:|---|
| **W1** | AI Agent Core Speed, Accuracy & Non-Destructive Draft UX | `E-01`–`E-06`, `E-11`–`E-14` (10) | `T-01`–`T-06` (6) | 6 / 6 | `done` |
| **W2** | Agent Gateway Streaming, Compaction & Multi-Provider | `E-07`–`E-10` (4) | `T-07`–`T-10` (4) | 4 / 4 | `done` |
| **W3** | Editor UX/UI Polish & Direct Canvas Manipulation | `E-15`–`E-19`, `E-35` (6) | `T-11`–`T-16` (6) | 6 / 6 | `done` |
| **W4** | Core Runtime Fixes, Perf, Memory & Multi-Effect Stack (v1.6) | `E-20`, `E-26`–`E-30` (6) | `T-17`–`T-22` (6) | 6 / 6 | `done` |
| **W5** | Motion Timeline Pro, Rigging Gizmos, Mesh & SM Extras (v1.7) | `E-23`–`E-25` (3) | `T-23`–`T-26` (4) | 4 / 4 | `done` |
| **W6** | Rive-Class Components, ViewModels, Auto Layout & Dev Handoff (v1.8) | `E-21`–`E-22`, `E-31`–`E-34` (6) | `T-27`–`T-32` (6) | 6 / 6 | `done` |
| **Total** | **All 6 Waves** | **35 items (`E-01`–`E-35`; 35 done)** | **32 tasks (`T-01`–`T-32`)** | **32 / 32 (100%)** | `done` |

---

## 3. Master Enhancement Registry (`E-01`–`E-35`)

Status legend: `todo` · `doing` · `review` · `fix` · `done` · `blocked`

### Pillar A — AI Agent & Workflow (`E-01`–`E-14`)

| ID | Priority | Wave | Task(s) | Enhancement / Optimization | Current Pain Point | Target Acceptance Proof | Status | Commit(s) |
|---|---|---|---|---|---|---|---|---|
| `E-01` | P0 | W1 | `T-01` | Symbolic `$ref` IDs & rich batch error diagnostics in `apply_commands` | LLM guesses integer IDs → `object id 1600 already exists` aborts 57-op batch | String `$ref` resolved atomically in Rust; errors return `{ failedOpIndex, conflictingId, nextFreeId }` | `done` | `1f6013c` |
| `E-02` | P0 | W1 | `T-02` | Budget-bounded `clone_subtree` with property overrides (replace blanket `duplicate` ban) | `duplicate` banned for DeepSeek → 8 neon buttons take 17 steps / 227s | `clone_subtree` clones up to N instances with `{ x, y, text, color }` overrides in 1 call; hostile count capped | `done` | `3671046` |
| `E-03` | P0 | W1 | `T-03` | Semantic measurement & layout tools (`measure_text`, `get_visual_bounds`, `layout_nodes`) | Text labels overlap SVG icons on all 8 buttons due to blind coordinate guessing | Exact Rust text/SVG bounds + `align`/`distribute`/`stackH`/`stackV`/`grid` tool; zero overlap in eval | `done` | `ca9f290` |
| `E-04` | P0 | W1 | `T-04` | `render_state_machine` / `render_scenario` tool for visual interaction verification | `render_frame` only renders static timelines; AI cannot inspect Hover/Pressed states | Tool runs scripted pointer/input steps and outputs labeled filmstrip PNG for VLM review | `done` | `e25ddab` |
| `E-05` | P1 | W1 | `T-04` | Visual diff & side-by-side `[Reference \| Draft]` critique composite | VLM misses proportion/alignment/color mismatches against attached reference image | Gateway/core builds side-by-side comparison PNG + optional crop zoom + pixel-diff metric | `done` | `e25ddab` |
| `E-06` | P1 | W1 | `T-04`, `T-08` | Motion design presets, stagger helper & anti-timid animation guardrails | Generated animations feel faint/subtle (small deltas, linear easing, no stagger) | High-level `animate_preset` / stagger batch helper + eval check for measurable motion delta & non-linear easing | `done` | `e25ddab`, `be60d83` |
| `E-07` | P0 | W2 | `T-07` | True SSE/NDJSON streaming for LLM tokens & reasoning summaries | Non-streaming `postJson` freezes UI 15–35s per turn with zero feedback | Gateway streams partial reasoning/status events live to `AgentPanel`; abort cancels upstream immediately | `done` | `6abd845` |
| `E-08` | P0 | W2 | `T-08` | Transcript context compaction & provider prompt caching | Growing transcript resends huge `get_document_summary` JSON & old PNGs every turn | Superseded summaries pruned; at most 2 recent render PNGs kept; prompt caching headers/markers enabled | `done` | `be60d83` |
| `E-09` | P1 | W2 | `T-08` | Adaptive reasoning effort & phase-aware model routing | `Reasoning: High` (32K output cap) wasted on trivial `validate` / `render_frame` calls | Gateway lowers reasoning effort on mechanical/validation turns; keeps high effort on planning & visual critique | `done` | `be60d83` |
| `E-10` | P1 | W2 | `T-09`, `T-10` | Multi-provider BYOK UI (DeepSeek, OpenAI, Anthropic, Gemini, OpenAI-compat) + token/cost meter | UI locks users to DeepSeek even though OpenAI/Anthropic/Gemini adapters exist in gateway | Provider selector + custom base URL in `AgentSettingsDialog`; per-turn token/elapsed/cost badge in chat | `done` | `7f9b287`, `971fac0` |
| `E-11` | P0 | W1 | `T-05` | Non-destructive AI Draft playback, scrubbing & interactive Preview | Pressing Play or Preview or switching to Design tab silently cancels the entire draft! | Users play, scrub timeline, test State Machine Preview, and toggle Before/After while draft is open | `done` | `9a682f2` |
| `E-12` | P1 | W1 | `T-05` | Decoupled AI Panel layout (side-by-side split or floating dock alongside Design Inspector) | Opening AI Agent hides Design Inspector; switching tabs cancels draft | Toggleable dual-pane or docked AI drawer keeping Design Inspector usable without losing draft | `done` | `9a682f2` |
| `E-13` | P1 | W1 | `T-06` | Selection-aware prompt scoping ("Edit selected") & per-turn checkpoint rollback | Hard to steer AI onto 1 button out of 8; no way to revert just turn #3 of a 5-turn chat | Selection context badge in composer + per-turn undo checkpoint restore | `done` | `3ac4b76` |
| `E-14` | P2 | W1 | `T-06` | Canvas Reference Overlay (pin attached reference image as translucent trace layer) | Hard for designer to visually compare draft alignment against reference image | Viewport overlay toggle (opacity 0–100%, offset/scale, keyboard toggle) rendered strictly as UI chrome | `done` | `3ac4b76` |

### Pillar B — Editor UX/UI & Design System (`E-15`–`E-20`, `E-35`)

| ID | Priority | Wave | Task(s) | Enhancement / Optimization | Current Pain Point | Target Acceptance Proof | Status | Commit(s) |
|---|---|---|---|---|---|---|---|---|
| `E-15` | P0 | W3 | `T-11` | Layers Panel Pro: node icons, 👁 Hide/Show, 🔒 Lock, search/filter, range-select, full context menu | Flat text tree with no icons/eye/lock/search; right-click only shows "Use as mask" | Core/editor visibility+lock support, SVG icons, search/filter bar, Shift range select, full context menu | `done` | `a1df60d` |
| `E-16` | P0 | W3 | `T-12` | Clean SVG Toolbar + Undo/Redo + Zoom % + View Toggles + Dirty indicator & unsaved guard | Emoji icons + verbose labels crowd toolbar; no zoom %, no undo buttons, silent unsaved data loss | Crisp SVG icon toolbar, Undo/Redo, Zoom menu, Rulers/Grid/Bones/Hitbox toggles, `•` dirty guard on Open/unload | `done` | `fd6b5e6` |
| `E-17` | P0 | W3 | `T-13` | Alignment, Distribution, Smart Spacing guides (`Alt` hover) & Snapping bug fixes | No Align/Distribute UI; snapping guides glitch under `Shift` lock and exact-float equality | Align/Distribute bar in `DesignPanel`, `Alt` distance overlay, epsilon snapping + full unit tests | `done` | `3b5c267` |
| `E-18` | P1 | W3 | `T-14` | Direct Canvas Manipulation: Gradient handles, Corner Radius handles, Pivot gizmo, Vertex convert, Booleans | Gradients/origins edited numerically only; vertices cannot convert straight↔cubic; no boolean ops | Draggable canvas gradient/pivot/radius handles, vertex mode toggle, Path Boolean ops (Union/Subtract/Intersect/Exclude) | `done` | `69621f6` |
| `E-19` | P1 | W3 | `T-15` | Multi-Artboard authoring + Assets & Design Tokens (Swatches/Variables) Panel | Hardcoded to 1 editable artboard; no reusable color swatches or font/image asset browser | Create/select/edit multiple artboards with presets; Assets tab for Swatches, Fonts, Images | `done` | `e57570d` |
| `E-20` | P1 | W4 | `T-21`, `T-22` | Format `1.6` Multi-Effect Stack (Drop Shadow, Inner Shadow, Layer Blur, Glow, Background Blur) | Single `effectMode` forces 6 stacked fake glow shapes per neon button | Ordered `Effect` stack on nodes across Rust/Web/Flutter/Editor with `minRuntime: 1.6` & image goldens | `done` | `7f5fe58` |
| `E-35` | P2 | W3 | `T-16` | Command Palette (`⌘K`) & Keyboard-First Action Registry | Deep features require hunting through menus/panels | Fuzzy `⌘K` palette covering tools, alignment, effects, view toggles, export, and AI quick-actions | `done` | `a323eab`, `fa32e82` |

### Pillar C — Animation, Timeline, Rigging & State Machine (`E-21`–`E-25`)

| ID | Priority | Wave | Task(s) | Enhancement / Optimization | Current Pain Point | Target Acceptance Proof | Status | Commit(s) |
|---|---|---|---|---|---|---|---|---|
| `E-21` | P1 | W6 | `T-27`, `T-28` | Format `1.8` Reusable Components / Nested Artboards + ViewModel Data Binding | 8 neon buttons duplicate 112 layers; no reusable interactive component or typed data binding | Nested Artboard instances + `ViewModel` properties (`string`/`number`/`bool`/`color`/`trigger`) synced on Rust/Web/React/Flutter/Editor | `done` | `5ac4568`, `f8a916d`, `c6a9406` |
| `E-22` | P1 | W6 | `T-29` | Format `1.8` Auto Layout / Responsive Flex Engine | Buttons cannot resize to fit text; icon+label placement breaks on localized strings | Rust-core Flexbox layout pass (`row`/`col`, `gap`, `padding`, `align`, `justify`, `hug`/`fill`) identical across all runtimes | `done` | `430094e`, `53a2de1` |
| `E-23` | P1 | W5 | `T-23`, `T-24` | Pro Timeline: Dope Sheet summary + time-stretch, Work Area loop, Keyframe copy/paste, Value Graph, Onion Skin & Motion Paths, Animate-mode bug fixes | No group retiming, no work area, copy loses keyframes, tiny isolated cubic box, no onion skin, Animate-mode pose bugs | Full pro timeline + graph editor + onion skin + motion path + fix `BACKLOG.md` §6 Animate/rotation/reparent bugs | `done` | `18dfb49`, `119b943` |
| `E-24` | P2 | W5 | `T-25` | Rigging Pro: Direct Bone handles, Brush Weight Painting, Constraint Gizmos, IK Pole Targets & Format `1.7` Mesh (`0x14 VERTICES`) | Rigging is numeric-only; sliced PNG parts rotate rigidly without soft mesh bend | Canvas bone/constraint gizmos, weight brush, IK pole target, and triangle/image mesh deformation across all 3 runtimes | `done` | `9e73bf7` |
| `E-25` | P2 | W5 | `T-26` | State Machine Extras: 2D Blend States, Additive Layers, Keyboard Listeners, Live Transition Progress & Solo State | Only 1D blend; no keyboard input; hard to debug active mixes in Preview | Format `1.7` 2D Blend + Additive + Keyboard Listener + visual transition progress & solo state in `StateGraph` | `done` | `12db07c` |
| `E-26` | P1 | W4 | `T-17` | Incremental Rebuild & Dirty-Subtree Diffing in `vbie-editor-core` | Every edit rebuilds full preview, re-queries tree/props, resends images & validates full clone | Subtree dirty tracking + incremental query/draw invalidation; measured ≥3x speedup on 300-node drag/scrub | `done` | `d3064b0` |
| `E-27` | P1 | W4 | `T-18` | Memory & Allocation Optimization (Replayer path GC, shrinking layer pool, zero-alloc trim/dash, bounded chord tables) | Replayer leaks path handles; Canvas2D layer pool never shrinks; per-frame `Vec` in trim/dash; 250 MB cubic chord spikes | Explicit `FREE_PATH` on rebuild, bounded shrinking pool, reusable scratch buffers, chord cap tests | `done` | `0c8ec67` |
| `E-28` | P0 | W4 | `T-19` | Critical Runtime Interaction Fixes (Instant-click `Pressed`, Trigger Queue, Occlusion/Clip-Aware Hit Testing) | Fast click skips `Pressed`; triggers dropped mid-mix; overlapping/clipped hitboxes all fire | Sub-step pointer replay, buffered trigger consumption, top-most opaque clipped hit-test + scenario goldens | `done` | `1543c2a` |
| `E-29` | P2 | W4 | `T-22` | Accelerated Offscreen Effect Cache & `vbie-gpu` (`wgpu`) Experimental Renderer Path | Canvas2D `ctx.filter` blurs stutter with >3 glow layers and drift across browsers | Static-layer effect bitmap cache in `@vbie/web` + `vbie-gpu` prototype matching golden tolerances + benchmark report | `done` | `f61f4ca`, `f92f7d5`, `14372ce` |
| `E-30` | P1 | W4 | `T-20` | Production Hardening: `wasm-opt` + CI cache, `cargo-fuzz`, Layer-Dependency Gate, Real-Device Benchmark Harness | `wasm-opt` disabled; no fuzzer; manual `cargo tree` check; ADR-0002 real-device fps still pending | CI enforces `cargo-deny`/layer check + `wasm-opt` size budget + fuzz targets + reproducible 10/50-player benchmark harness | `done` | `629de82`, `1ffac16` |

### Pillar E — Developer Experience & Handoff (`E-31`–`E-34`)

| ID | Priority | Wave | Task(s) | Enhancement / Optimization | Current Pain Point | Target Acceptance Proof | Status | Commit(s) |
|---|---|---|---|---|---|---|---|---|
| `E-31` | P1 | W6 | `T-30` | Preview "Code / Handoff" Tab (live React, Web & Flutter snippets) | Developers manually inspect `.vbie.json` to find state machine, input, event, and text-run names | Auto-generated copyable `@vbie/react`, `@vbie/web`, and `vbie_flutter` snippets bound to current file | `done` | `18847c3`, `dc29c9e` |
| `E-32` | P1 | W6 | `T-30` | Typed Controller Codegen (`vbie-cli codegen-types` → `.ts` / `.g.dart`) | Stringly-typed `setBool('isHover', ...)` prone to silent runtime typos | CLI emits typed TS and Dart controller wrappers verified by `tsc` and `dart analyze` | `done` | `18847c3`, `dc29c9e` |
| `E-33` | P1 | W6 | `T-31` | Live Performance & Budget HUD in Editor (FPS, Draw Calls, Effect Layers, `.vbie` Gzip Size, `minRuntime`) | Designers have no visibility when their file exceeds mobile GPU budget or bumps `minRuntime` | Compact toggleable HUD in Viewport/Preview powered by `perf_report` + `validate` | `done` | `2f0de46`, `ef53a50`, `a010c86` |
| `E-34` | P2 | W6 | `T-32` | Direct Figma Import (Figma JSON / Clipboard / API → Native `vbie` Nodes) | SVG import flattens text, loses effects/auto-layout, and creates noisy paths | Importer recovers native Rect/Ellipse/Text/Gradient/Effects/AutoLayout with bounded hostile-input checks | `done` | `33243c5`, `a865d2e`, `92dce72` |

---

## 4. Task Execution & Multi-Agent Lock Board (`T-01`–`T-32`)

> **Agents:** Update your row here when claiming (`doing`), submitting for review (`review`), fixing (`fix`), or completing (`done`). Always mirror status updates to `docs/progress/2026-12-17-v2-enhancements-progress.html`.

| Task | Wave | Track | Covers | Depends On | Exclusive Write Scope (Primary Files) | Status | Claimed By | Branch | Reviewer | Commits |
|---|---|---|---|---|---|---|---|---|---|---|
| `T-01` | W1 | A (Core) | `E-01` | — | `vbie-editor-core/src/{command,edit/mod,tools/edit,tools/schema}.rs` | `done` | Antigravity | `main` | self-check | `1f6013c` |
| `T-02` | W1 | A (Core) | `E-02` | `T-01` | `vbie-editor-core/src/{structure,tools/edit,tools/schema}.rs`, `agent-gateway/src/{deepseek,gateway,providers}.ts` | `done` | Antigravity | `main` | self-check | `3671046` |
| `T-03` | W1 | A (Core) | `E-03` | `T-02` | `vbie-editor-core/src/{measure,layout_tools,tools/*}.rs`, `vbie-editor-wasm` | `done` | Antigravity | `main` | self-check | `ca9f290` |
| `T-04` | W1 | B (Core+GW) | `E-04`, `E-05`, `E-06` | `T-03` | `vbie-editor-core/src/{render,tools/*}.rs`, `agent-gateway/src/{png,providers,motion_presets}.ts` | `done` | Antigravity | `main` | self-check | `e25ddab` |
| `T-05` | W1 | C (Editor) | `E-11`, `E-12` | — | `editor/src/app/{agent-draft,App,preview}.ts*`, `editor/src/panels/AgentPanel.tsx` | `done` | Antigravity | `main` | self-check | `9a682f2` |
| `T-06` | W1 | C (Editor) | `E-13`, `E-14` | `T-05` | `editor/src/panels/{AgentPanel,AgentChatTurn}.tsx`, `editor/src/viewport/{Viewport,overlay}.ts*`, `editor/src/store/ui.ts` | `done` | Antigravity | `main` | self-check | `3ac4b76` |
| `T-07` | W2 | A (GW+UI) | `E-07` | `T-05` | `agent-gateway/src/{providers,gateway,stream}.ts`, `editor/src/core/agent-client.ts`, `editor/src/panels/AgentChatTurn.tsx` | `done` | Antigravity | `main` | self-check | `6abd845` |
| `T-08` | W2 | A (GW) | `E-08`, `E-09`, `E-06` | `T-07`, `T-04` | `agent-gateway/src/{providers,compaction,routing}.ts`, `agent-gateway/eval/*` | `done` | Antigravity | `main` | self-check | `be60d83` |
| `T-09` | W2 | B (GW) | `E-10` | `T-07` | `agent-gateway/src/{gateway,providers,provider_config}.ts` | `done` | Antigravity | `main` | self-check | `7f9b287` |
| `T-10` | W2 | B (Editor) | `E-10` | `T-09` | `editor/src/core/agent-settings.ts`, `editor/src/panels/{AgentSettingsDialog,AgentPanel,AgentChatTurn}.tsx` | `done` | Antigravity | `main` | self-check | `971fac0` |
| `T-11` | W3 | A (Editor) | `E-15` | — | `vbie-editor-core/src/inspect.rs`, `editor/src/panels/{LayersPanel,layers}.ts*`, `editor/src/store/ui.ts` | `done` | Antigravity | `main` | self-check | `a1df60d` |
| `T-12` | W3 | B (Editor) | `E-16` | — | `editor/src/app/{Toolbar,icons,App}.ts*`, `editor/src/io/files.ts` | `done` | Antigravity | `main` | self-check | `fd6b5e6` |
| `T-13` | W3 | C (Editor) | `E-17` | — | `editor/src/panels/{DesignPanel,AlignBar}.tsx`, `editor/src/tools/snap.ts`, `editor/src/viewport/overlay.ts` | `done` | Antigravity | `main` | self-check | `3b5c267` |
| `T-14` | W3 | D (Core+UI) | `E-18` | `T-13` | `vbie-editor-core/src/{boolean_ops,command}.rs`, `editor/src/tools/{select,vertex,gradient_handles}.ts` | `done` | Antigravity | `main` | self-check | `69621f6` |
| `T-15` | W3 | A (Core+UI) | `E-19` | `T-11` | `vbie-editor-core/src/{doc,artboard,swatches}.rs`, `editor/src/panels/AssetsPanel.tsx` | `done` | Antigravity | `main` | self-check | `e57570d` |
| `T-16` | W3 | B (Editor) | `E-35` | `T-12` | `editor/src/app/{CommandPalette,commands,shortcuts}.ts*` | `done` | Codex/Claude | `main` | fresh review | `a323eab`, `fa32e82` |
| `T-17` | W4 | A (Core) | `E-26` | — | `vbie-editor-core/src/{editor,preview,doc}.rs`, `vbie-editor-wasm/src/lib.rs` | `done` | Codex/Antigravity | `main` | self-check | `d3064b0` |
| `T-18` | W4 | B (Runtime) | `E-27` | — | `vbie-runtime/src/{trim,dash,cubic}.rs`, `runtimes/web/src/{replayer,layer_pool}.ts` | `done` | Antigravity | `main` | self-check | `0c8ec67` |
| `T-19` | W4 | C (Runtime) | `E-28` | — | `vbie-runtime/src/state_machine/*`, `vbie-runtime/src/hit.rs`, `fixtures/scenarios/*` | `done` | Codex/Antigravity | `main` | self-check | `1543c2a` |
| `T-20` | W4 | D (CI/Sec) | `E-30` | — | `.github/workflows/ci.yml`, `scripts/*`, `core/fuzz/*`, `docs/adr/0002-p0-spike-results.md` | `done` | Codex/Claude | `main` | fresh review | `629de82`, `1ffac16`, `eb4f81d` |
| `T-21` | W4 | A (Format) | `E-20` | `T-17`, `T-18` | `spec/registry.json`, `vbie-draw`, `vbie-runtime/src/emit/*`, `vbie-raster`, `runtimes/{web,flutter}` | `done` | Antigravity | `main` | self-check | `7f5fe58` |
| `T-22` | W4 | A (GPU+UI) | `E-20`, `E-29` | `T-21` | `core/crates/vbie-gpu/*`, `runtimes/web/src/effect_cache.ts`, `editor/src/panels/LayerEffect.tsx` | `done` | Codex/Claude | `feat/enh-w4-t22-wgpu` | fresh review | `f61f4ca`, `f92f7d5`, `14372ce`, `b9f9179` |
| `T-23` | W5 | A (Core+UI) | `E-23` | `T-17` | `vbie-editor-core/src/{keyframe_edit,clip,place,transform}.rs`, `editor/src/panels/{Timeline,TimelineRows,timeline-model}.ts*` | `done` | Antigravity | `main` | self-check | `18dfb49` |
| `T-24` | W5 | B (Editor) | `E-23` | `T-23` | `editor/src/panels/{GraphEditor,graph}.ts*`, `editor/src/viewport/{overlay,onion_skin}.ts` | `done` | Antigravity | `main` | self-check | `119b943` |
| `T-25` | W5 | C (Format) | `E-24` | `T-21` | `spec/registry.json` (v1.7 mesh/pole), `vbie-draw`, `vbie-runtime/src/{rig,constraints}/*`, `runtimes/{web,flutter}`, `editor/src/tools/{bone,weight_brush}.ts` | `done` | Antigravity | `main` | self-check | `9e73bf7` |
| `T-26` | W5 | D (Format) | `E-25` | `T-19`, `T-25` | `spec/registry.json` (v1.7 SM extras), `vbie-runtime/src/state_machine/*`, `runtimes/{web,react,flutter}`, `editor/src/panels/{StateGraph,SmInspector}.tsx` | `done` | Antigravity | `main` | self-check | `12db07c` |
| `T-27` | W6 | A (Format) | `E-21` | `T-26` | `spec/registry.json` (v1.8 components/VM), `vbie-runtime/src/{component,viewmodel}/*`, `vbie-ffi`, `vbie-wasm` | `done` | Antigravity | `main` | self-check | `5ac4568` |
| `T-28` | W6 | A (RT+UI) | `E-21` | `T-27` | `runtimes/{web,react,flutter}`, `editor/src/panels/{ComponentsPanel,ViewModelPanel}.tsx` | `done` | Codex/Claude | `feat/enh-w6-t28-t30-parity` | fresh review | `f8a916d`, `c6a9406` |
| `T-29` | W6 | B (Format) | `E-22` | `T-27` | `spec/registry.json` (v1.8 layout), `vbie-runtime/src/layout/*`, `editor/src/panels/LayoutSection.tsx` | `done` | Codex/Claude | `feat/enh-w6-t29-layout` | fresh review | `430094e`, `53a2de1` |
| `T-30` | W6 | C (DevX) | `E-31`, `E-32` | `T-28` | `core/crates/vbie-cli/src/codegen_types.rs`, `editor/src/panels/CodeHandoffPanel.tsx` | `done` | Codex/Claude | `feat/enh-w6-t28-t30-parity` | fresh review | `18847c3`, `dc29c9e` |
| `T-31` | W6 | D (Editor) | `E-33` | `T-17` | `editor/src/viewport/PerfHud.tsx`, `editor/src/app/App.tsx` | `done` | Codex/Claude | `main` | fresh review | `2f0de46`, `ef53a50`, `a010c86`, `dde16ce` |
| `T-32` | W6 | D (Core+UI) | `E-34` | `T-29`, `T-21` | `vbie-editor-core/src/figma_import.rs`, `editor/src/io/figma.ts` | `done` | Codex/Claude | `main` | fresh review | `33243c5`, `a865d2e`, `92dce72` |

---

## 5. Activity Log (Append-Only Multi-Agent Handoff Log)

- `2026-12-17` — Initialized V2 Enhancement & Optimization Tracker (`E-01`–`E-35`), 6-wave / 32-task multi-agent plan (`docs/superpowers/plans/2026-12-17-vbie-enhancements-plan.md`), and Vietnamese progress dashboard (`docs/progress/2026-12-17-v2-enhancements-progress.html`). All 32 tasks ready to claim starting with Wave 1 (`T-01`, `T-05`) and parallel-safe Wave 3/4 roots (`T-11`, `T-12`, `T-13`, `T-17`, `T-18`, `T-19`, `T-20`).
- `2026-12-17` — Completed first 10 enhancements (`E-01`–`E-10`, tasks `T-01`–`T-04` and `T-07`–`T-10`, commits `1f6013c`..`971fac0`): symbolic `$ref` IDs + batch error diagnostics, budgeted `clone_subtree`, `measure_text` / `get_visual_bounds` / `layout_nodes`, `render_state_machine` + `animate_preset` + strip motion diff, SSE/NDJSON streaming, transcript compaction + prompt caching + adaptive reasoning routing, and multi-provider BYOK (DeepSeek/OpenAI/Anthropic/Gemini/OpenAI-compatible) + token/cost telemetry badge.
- `2026-12-18` — Completed Batch 3 (`E-21`–`E-30`, tasks `T-17`–`T-20`, `T-22`–`T-29`, commits `d3064b0`..`430094e`): incremental rebuild & memory/scratch optimizations, runtime fast-click/trigger/occlusion fixes, CI hardening + fuzzing + benchmark, Web effect cache + `vbie-gpu`, Pro Timeline + Graph/Onion/MotionPath, Format `1.7` skinned `Mesh` + IK pole targets + SM `BlendState2D`/additive/keyboard/preview debugger, and Format `1.8` reusable `ComponentInstance` + `ViewModel` + deterministic Flexbox `Auto Layout` across Rust/FFI/WASM/Web/React/Flutter/Editor (`30/35` enhancements, `28/32` tasks complete).

- `2026-12-19` — Recorded the four Batch 4 implementation commits on `main` and reviewed them independently. Full `scripts/check-all.sh` passed at `5460160`. Cross-wave review reopened `T-20`, `T-22`, `T-28`, and `T-29` against the original acceptance criteria. The rows marked `fix` have implementation commits and open findings. See the [close-out review](progress/2026-12-19-v2-enhancements-results.html).
- `2026-12-19` — Owner requested implementation of the eight remaining acceptance tasks. Codex claimed `T-16`, `T-20`, `T-22`, `T-28`–`T-32` for the fix round shown above.
- `2026-12-19` — Closed the eight acceptance tasks (`T-16`, `T-20`, `T-22`, `T-28`–`T-32`). Codex started the round; Claude finished `T-20`, `T-30` and `T-32`, ran fresh reviews of every task, fixed the Important findings in `T-22` (`14372ce`), `T-31` (`a010c86`) and `T-32` (`92dce72`), had the fixes re-reviewed, and merged the four branches into `main` (`7a6dffe`). Full `scripts/check-all.sh` passed on the merge. Phone measurements in ADR-0002 stay pending because no phone was connected. See the [results page](progress/2026-12-19-v2-enhancements-results.html).
