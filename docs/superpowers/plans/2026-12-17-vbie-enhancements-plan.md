# V2 Program — Editor, AI Agent, Runtime & Rive-Parity Enhancements: Implementation Plan

Master Tracker: [`docs/ENHANCEMENTS.md`](../../ENHANCEMENTS.md) (`E-01`–`E-35`).
Progress Page (Vietnamese): [`docs/progress/2026-12-17-v2-enhancements-progress.html`](../../progress/2026-12-17-v2-enhancements-progress.html).
Branch strategy: isolated per-task branches (`feat/enh-w<W>-t<N>`) merged locally into `main` after independent review (`Approved`). Local commits only; never push unless the owner explicitly asks.

---

## Global Constraints

- Follow [`RULES.md`](../../../RULES.md), [`AGENTS.md`](../../../AGENTS.md), and package-level `AGENTS.md` strictly.
- **TDD mandatory:** write failing tests first (RED), implement minimal clean code (GREEN), run `scripts/check-all.sh --quick` during iteration and full `scripts/check-all.sh` before claiming done.
- **Code & task hygiene:** keep files ≤ ~400 lines and each task diff ≤ ~400 changed lines (excluding generated code, goldens, lockfiles). Split sub-commits cleanly if a task spans Rust + TS + Dart.
- **Safety & determinism:** `#![forbid(unsafe_code)]` everywhere except `vbie-ffi`; zero `unwrap()`/`expect()` outside tests; all untrusted inputs (JSON, binary, SVG, Figma JSON, images, tool args, pointer floods) strictly bounded in time and memory with regression tests at and just above every limit.
- **Coverage:** aggregate core coverage ≥ 90%, `vbie-editor-core` ≥ 90%, `vbie-runtime` ≥ 90%.
- **Format & goldens:** never renumber `spec/registry.json`; regenerate via `cargo run -p vbie-codegen` in `core/`; never edit goldens by hand; existing format `1.0`–`1.5` goldens stay byte-identical unless an explicit Call authorizes a fix.
- **Multi-agent locking:** every agent MUST claim its task in `docs/ENHANCEMENTS.md` §4 before editing, respect `Exclusive Write Scope`, and serialize any task touching `spec/registry.json` (`T-21` → `T-25` → `T-26` → `T-27` → `T-29`).

---

## Calls (Architectural Decisions)

- **Call 1 (Symbolic `$ref` IDs):** `apply_commands` accepts optional string refs (`"$btn"`, `"$label"`) anywhere an object ID is accepted (both in `create` definitions and in subsequent `set`/`place`/`setKeyframe`/`addTransition`/`addListener`/`addConstraint` commands inside the same batch). Resolution runs strictly inside `vbie-editor-core` in one atomic pass, never in TS or gateway — because eliminating manual integer guessing removes `object id N already exists` failures completely.
- **Call 2 (Budgeted `clone_subtree`):** Re-enable cloning for AI agents through a dedicated `clone_subtree` Rust tool (and core `Command::CloneSubtree`) capped at `MAX_CLONE_NODES = 1024` total created objects per call, with typed property overrides (`x`, `y`, `scaleX`, `scaleY`, `rotation`, `opacity`, `text`, `fillColor`, `strokeColor`, `effectColor`, `name`) — because cloning 1 template button 8× replaces ~500 raw commands with 1 tool call while remaining safe against exponential expansion attacks.
- **Call 3 (Non-Destructive Draft Preview):** Decouple `useAgentDraft` from `ui.playing`, `ui.preview`, and inspector tab switches. While an agent draft is in `ready` state, the user may scrub the timeline, play animations, enter State Machine Preview, inspect layers/properties (read-only), and toggle a Before/After view without discarding the draft. Only explicit `Reject`, file replacement, or starting a new edit outside the draft closes it (with confirmation if unsaved draft exists).
- **Call 4 (Gateway SSE Streaming + Context Compaction):** Upgrade `POST /v1/agent/run` NDJSON stream to emit `delta` (reasoning/assistant text) and `usage` (input/output/cached tokens, elapsedMs) events in real time. Prune superseded `get_document_summary` outputs from provider transcripts and retain at most 2 recent review PNGs in active context — because cutting prompt bloat slashes turn latency and token spend by >50%.
- **Call 5 (Visibility & Lock as Editor/Format Properties):** `hidden` and `locked` live on scene nodes in `vbie-editor-core` (`hidden` skips emission & hit testing in runtime if persisted, or editor-only metadata in `.vbie.json` `editor` block for `locked` so `minRuntime` stays `1.0` for unlocked/visible files). Using `hidden` as an optional skippable property or editor-layer opacity/visibility ruling is recorded in ADR-0012 before `T-11` touches schema; prefer storing `locked` purely in the `.vbie.json` `editor` block and `visible` (default `true`) cleanly in core.
- **Call 6 (Runtime Interaction P1 Fixes):** `T-19` fixes instant-click `Pressed` skipping via ordered sub-step pointer processing inside `advance()`, buffers triggers fired during non-interruptible mixes (1-slot per trigger consumed on mix end or overwritten), and makes hit testing occlusion- and clip/opacity-aware (top-most non-transparent hit inside ancestor clips). Existing `fixtures/scenarios/button.json` goldens remain byte-identical; new regression scenarios (`button-fast-click.json`, `button-occlusion.json`) lock the new behavior across Rust/TS/Dart.
- **Call 7 (Format `1.6` Multi-Effect Stack — ADR-0012):** Add non-skippable `effects` child objects (`900–919`: `DropShadow`, `InnerShadow`, `LayerBlur`, `OuterGlow`, `BackgroundBlur`) while keeping format `1.5` scalar `effectMode`/`effectRadius`/`effectColor` backward-compatible. Draw list v1.6 adds effect-stack opcodes with `MAX_EFFECTS_PER_NODE = 8` and `MAX_BLUR_RADIUS = 64`.
- **Call 8 (GPU Renderer & Web Effect Cache — ADR-0013):** `@vbie/web` caches rasterized effect bitmaps for static subtrees keyed by `(nodeId, geometryRev, effectHash, dpr)` with LRU cap (`64 MiB`). `core/crates/vbie-gpu` (`wgpu`, optional workspace crate, never depended on by `vbie-wasm`/`vbie-ffi`) implements the same draw list for desktop/heavy benchmarks without bloating WASM/mobile binaries.
- **Call 9 (Format `1.7` Mesh & State Machine Extras — ADR-0014):** Extend `rig` (`600–699`) with `MeshVertices` / `TriangleIndices` + `IKConstraint.poleTargetId` and draw-list opcode `0x14 VERTICES` (capped at `MAX_MESH_VERTICES = 4096`, `MAX_MESH_TRIANGLES = 8192`). Extend `state_machine` (`400–499`, skippable) with `Blend2DState`, `Layer.blendMode` (`override`/`additive`), and `KeyboardListener`.
- **Call 10 (Format `1.8` Components, ViewModels & Auto Layout — ADR-0015):** Reserve `700–799` for Flexbox `Layout` (`FlexContainer`, `FlexItem`) and `800–899` for `ComponentInstance` (nested artboard ref, cycle-checked, `MAX_COMPONENT_DEPTH = 16`) + `ViewModel` / `ViewModelProperty` / `PropertyBinding`. Expose identical `viewModel()` API on Rust, `@vbie/web`, `@vbie/react`, and `vbie_flutter`.
- **Call 11 (DevX Codegen & Figma Import):** `vbie-cli codegen-types` generates deterministic `.d.ts` and `.g.dart` controllers with zero runtime dependencies. Direct Figma import lives in `vbie-editor-core/src/figma_import.rs` (pure Rust, bounded JSON depth ≤ 64, nodes ≤ 4096, bytes ≤ 8 MiB) so both Editor and `vbie-cli` / AI agents share it.

---

## Shared Contracts

### 1. Symbolic Ref & Rich Batch Error Contract (`T-01`)
```json
// Input inside apply_commands
{
  "commands": [
    { "op": "create", "parentId": 1, "ref": "$btn", "object": { "type": "Group", "name": "Btn_1", "children": [
      { "type": "Shape", "ref": "$bg", "children": [{ "type": "Rect", "ref": "$rect", "width": 200, "height": 56 }] }
    ]}},
    { "op": "set", "id": "$rect", "key": "cornerRadius", "value": 16 }
  ]
}
// Success output
{ "created": [101, 102, 103], "refs": { "$btn": 101, "$bg": 102, "$rect": 103 }, "nextFreeId": 104 }
// Structured error output
{ "error": { "code": "duplicateId", "message": "object id 1600 already exists", "failedOpIndex": 14, "conflictingId": 1600, "conflictingName": "Btn_ThankYou", "nextFreeId": 1842 } }
```

### 2. New Shared Rust Agent Tools (`T-02`–`T-04`)
| Tool | Arguments | Output |
|---|---|---|
| `clone_subtree` | `{ sourceId, parentId, count: 1..=32, overrides?: [{ name?, x?, y?, scaleX?, scaleY?, rotation?, opacity?, text?, fillColor?, strokeColor?, effectColor? }] }` | `{ roots: number[], createdCount: number, nextFreeId: number }` |
| `measure_text` | `{ text, fontId?, fontSize, lineHeight?, letterSpacing?, maxWidth? }` | `{ width, height, baseline, lines: number }` |
| `get_visual_bounds` | `{ ids: number[], animation?, time? }` | `{ bounds: [{ id, x, y, width, height, centerX, centerY }] }` |
| `layout_nodes` | `{ ids: number[], mode: "align"\|"distribute"\|"stackH"\|"stackV"\|"grid"\|"centerInArtboard", align?, gap?, columns?, padding? }` | `{ moved: [{ id, x, y }] }` |
| `render_state_machine` | `{ machine?: string, steps: [{ kind: "advance"\|"pointer"\|"setBool"\|"setNumber"\|"fireTrigger", ... }], width, height }` | PNG filmstrip (`ToolResult::Png`) + step labels |
| `animate_preset` | `{ animationId, targets: number[], preset: "fadeIn"\|"popIn"\|"slideUp"\|"pulseGlow"\|"hoverLift"\|"pressSquish"\|"borderSweep", startTime, duration, stagger?, intensity? }` | `{ createdKeyframes: number, animationId: number }` |

### 3. Gateway Streaming Event Contract (`T-07`, `T-09`)
Every line emitted by `POST /v1/agent/run` (NDJSON):
- `{ type: "plan", runId, text }`
- `{ type: "delta", runId, channel: "reasoning" | "assistant", text }`
- `{ type: "tool_call", runId, callId, name, args }`
- `{ type: "tool_result", runId, callId, result }`
- `{ type: "usage", runId, step, inputTokens, outputTokens, cachedTokens, elapsedMs, estimatedUsd? }`
- `{ type: "done", runId, steps, totalUsage }` | `{ type: "error", runId, code, message? }`

### 4. Multi-Agent Parallelism & Wave Dependency Graph

```mermaid
flowchart LR
  subgraph W1["Wave 1: AI Speed + Non-Destructive Draft"]
    T01["T-01 $ref + errors"] --> T02["T-02 clone_subtree"] --> T03["T-03 measure + layout"] --> T04["T-04 render_sm + diff + presets"]
    T05["T-05 Draft Play/Preview + Split"] --> T06["T-06 Selection Scope + Ref Overlay"]
  end
  subgraph W2["Wave 2: Gateway Stream & Multi-Provider"]
    T05 --> T07["T-07 SSE Streaming"]
    T07 --> T08["T-08 Compaction + Routing"]
    T04 --> T08
    T07 --> T09["T-09 Multi-Provider GW"] --> T10["T-10 Multi-Provider UI + Cost"]
  end
  subgraph W3["Wave 3: Editor UX & Direct Canvas"]
    T11["T-11 Layers Pro"] --> T15["T-15 Multi-Artboard + Assets"]
    T12["T-12 SVG Toolbar + Dirty Guard"] --> T16["T-16 Command Palette ⌘K"]
    T13["T-13 Align + Snap Fixes"] --> T14["T-14 Canvas Handles + Booleans"]
  end
  subgraph W4["Wave 4: Engine Perf + v1.6 Effects"]
    T17["T-17 Incremental Rebuild"]
    T18["T-18 Memory + Zero-Alloc"]
    T19["T-19 Runtime P1 Interaction"]
    T20["T-20 CI Fuzz + Bench + wasm-opt"]
    T17 --> T21["T-21 Format 1.6 Multi-Effects"]
    T18 --> T21
    T21 --> T22["T-22 Effect Cache + vbie-gpu + UI"]
  end
  subgraph W5["Wave 5: Motion Pro + Rig + SM (v1.7)"]
    T17 --> T23["T-23 Dope Sheet + Work Area + Animate Fixes"] --> T24["T-24 Value Graph + Onion Skin"]
    T21 --> T25["T-25 Rig Gizmos + Mesh v1.7"]
    T19 --> T26["T-26 SM 2D Blend + Additive + Keys"]
    T25 --> T26
  end
  subgraph W6["Wave 6: Components + Layout (v1.8) + DevX"]
    T26 --> T27["T-27 Format 1.8 Components + ViewModels Core"] --> T28["T-28 Runtimes + Editor Components/VM"]
    T27 --> T29["T-29 Format 1.8 Auto Layout"]
    T28 --> T30["T-30 Code Handoff + Typed Codegen"]
    T17 --> T31["T-31 Live Perf & Budget HUD"]
    T29 --> T32["T-32 Direct Figma Import"]
    T21 --> T32
  end
```

**Safe Parallel Slots (4 concurrent agents with zero file overlap):**
- **Sprint 1 (Day 1):** Agent 1 → `T-01` (Rust tools), Agent 2 → `T-05` (Editor draft UX), Agent 3 → `T-11` (Layers panel), Agent 4 → `T-18` (Runtime memory/alloc) or `T-19` (Runtime P1 interaction).
- **Sprint 2:** Agent 1 → `T-02` → `T-03`, Agent 2 → `T-06` → `T-07`, Agent 3 → `T-12` (Toolbar), Agent 4 → `T-13` (Align/Snap) or `T-17` (Incremental rebuild).
- **Sprint 3:** Agent 1 → `T-04`, Agent 2 → `T-08` / `T-09` → `T-10`, Agent 3 → `T-14` / `T-15` / `T-16`, Agent 4 → `T-20` (CI/Fuzz/Bench).
- **Format-Serialization Rule:** Only ONE agent may touch `spec/registry.json` at a time, strictly in order: `T-21` (v1.6) → `T-25` (v1.7a) → `T-26` (v1.7b) → `T-27` (v1.8a) → `T-29` (v1.8b).

---

## Review Focus

- **W1–W2 (AI):** Symbolic ref cycle/dangling-ref rejection; `clone_subtree` hostile fan-out cap (`count * subtree_size <= 1024`); draft transaction integrity when toggling Play/Preview/Design tab; upstream abort cleanly closes HTTP streams without leaking gateway run slots; zero API key leakage in logs or localStorage errors.
- **W3 (Editor UX):** Every new drag gesture (gradient handle, pivot gizmo, corner radius, marquee) obeys all exit paths (`pointerup`, `pointercancel`, `blur`, second pointer, `Escape`, unmount) as a single `LiveEdit` undo step; `Select` elements blur after change.
- **W4 (Core/Perf/Effects):** Zero panics across FFI; `minRuntime: 1.6` forward-compat rejection by pre-P3 CLI; pixel parity within tolerance across `vbie-raster`, `@vbie/web`, and `vbie_flutter`; no memory growth across 1,000 rebuild cycles.
- **W5–W6 (Motion/Rig/Components/Layout):** Byte-identical draw lists across Rust/TS/Dart for every new fixture (`mesh-rig`, `sm-blend2d`, `components-vm`, `auto-layout`); component cycle detection (`A -> B -> A`); layout convergence under nested flex containers and zero/infinite sizes; hostile Figma JSON rejection.

---

## Wave 1 — AI Agent Speed, Accuracy & Non-Destructive Draft UX (`T-01`–`T-06`)

### Task 1: Symbolic `$ref` IDs & Structured Batch Error Diagnostics (`E-01`)
- **Wave / Track:** W1 · Track A (Core) · **Depends On:** None
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{command.rs,edit/mod.rs,tools/edit.rs,tools/schema.rs}`, `core/crates/vbie-editor-core/tests/ai_tools.rs`
- **Interfaces:**
  - `IdRef` enum (`Id(u32)` | `Ref(String)`) deserialized seamlessly from integer or `"$..."` string in `Command` and `NewObject`.
  - `EditError::DuplicateId { id, failed_op_index, conflicting_name, next_free_id }` + structured JSON serialization in `tools::edit::apply`.
  - `apply_commands` response adds `"refs": { "$name": id }` and `"nextFreeId": u32`.
- **Steps:**
  1. Write failing Rust tests in `ai_tools.rs`: `symbolic_ref_create_and_keyframe_in_one_batch`, `symbolic_ref_duplicate_ref_name_rejected`, `symbolic_ref_unknown_ref_reports_op_index`, `duplicate_numeric_id_returns_next_free_id_and_conflict_name`.
  2. Run `cargo test -p vbie-editor-core --test ai_tools` → RED.
  3. Implement `IdRef` resolution pass in `tools/edit.rs` before `editor.apply()`, preserve exact rollback on any op failure, and update `schema.rs` + regenerate `core-tools.generated.ts`.
  4. Run `cargo test -p vbie-editor-core` → GREEN; rebuild WASM (`scripts/build-editor-wasm.sh`); run `scripts/check-all.sh`.
- **Commit:** `feat(editor-core): add symbolic $ref IDs and structured batch error diagnostics`

### Task 2: Budgeted `clone_subtree` with Property Overrides (`E-02`)
- **Wave / Track:** W1 · Track A (Core + Gateway) · **Depends On:** `T-01`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{structure.rs,tools/edit.rs,tools/schema.rs}`, `packages/agent-gateway/src/{deepseek.ts,gateway.ts,providers.ts}`
- **Interfaces:**
  - `Command::CloneSubtree { source_id, parent_id, count, overrides }` capped at `MAX_CLONE_NODES = 1024` created nodes per call and `count <= 32`.
  - Overrides apply to root transform/opacity/name plus first matching child `TextRun.text`, `Fill`/`Stroke` `SolidColor.color`, or `effectColor` (or named target map `{ "Label": { "text": "SEARCH" } }`).
  - Update `DEEPSEEK_INSTRUCTIONS` to instruct template-once + `clone_subtree` for repeated grids/lists (keeping legacy raw `duplicate` blocked).
- **Steps:**
  1. Write failing tests: `clone_subtree_creates_8_neon_buttons_with_distinct_labels_and_colors`, `clone_subtree_rejects_exceeding_1024_node_budget`, `clone_subtree_single_undo_restores_document`.
  2. Run tests → RED.
  3. Implement `CloneSubtree` in Rust core + `tools/edit.rs` + `tools/schema.rs`, rebuild WASM & tool catalog, update gateway instructions and Vitest tests.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(ai-tools): add budgeted clone_subtree with named overrides`

### Task 3: Semantic Measurement & Layout Tools (`measure_text`, `get_visual_bounds`, `layout_nodes`) (`E-03`)
- **Wave / Track:** W1 · Track A (Core + WASM) · **Depends On:** `T-02`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{measure.rs,layout_tools.rs,tools/mod.rs,tools/schema.rs}`, `core/crates/vbie-editor-wasm/src/lib.rs`, `editor/src/core/editor-core.ts`
- **Interfaces:**
  - `measure_text`: shapes text via `vbie-runtime`'s exact `rustybuzz` + `ttf-parser` pipeline, returning `{ width, height, baseline, lines }`.
  - `get_visual_bounds`: returns exact world-space visual AABBs for arbitrary node IDs (including `Text`, imported SVG groups, and posed animations).
  - `layout_nodes`: computes exact `x`/`y` deltas for `align`, `distribute`, `stackH`, `stackV`, `grid`, and `centerInArtboard`, applied atomically via `Command::Transform` (1 undo step).
- **Steps:**
  1. Write failing tests: `measure_text_matches_runtime_shaping_bounds`, `layout_nodes_stack_h_prevents_icon_label_overlap`, `layout_nodes_grid_2x4_centers_in_artboard`, `layout_nodes_single_undo`.
  2. Run tests → RED.
  3. Implement `layout_tools.rs` and wire all 3 tools in `tools/mod.rs` & `schema.rs`, rebuild WASM + `core-tools.generated.ts`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(ai-tools): add measure_text, get_visual_bounds, and layout_nodes tools`

### Task 4: `render_state_machine`, Side-by-Side Reference Diff & Motion Presets (`E-04`, `E-05`, `E-06`)
- **Wave / Track:** W1 · Track B (Core + Gateway) · **Depends On:** `T-03`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{render.rs,motion_presets.rs,tools/mod.rs,tools/schema.rs}`, `packages/agent-gateway/src/{png.ts,providers.ts}`
- **Interfaces:**
  - `render_state_machine`: runs a bounded (`<= 16` steps) interaction sequence (pointer move/down/up, `setBool`, `setNumber`, `fireTrigger`, `advance`) on a cloned runtime instance and emits a side-by-side PNG strip (`<= 1M px`).
  - `animate_preset`: generates rich cubic/spring keyframes with configurable `stagger` and `intensity` for common motion patterns (`fadeIn`, `popIn`, `slideUp`, `pulseGlow`, `hoverLift`, `pressSquish`, `borderSweep`).
  - Gateway `png.ts`: optional `composeComparisonPng(referenceJpeg, renderedPng)` creating a side-by-side critique image + normalized pixel-delta score.
- **Steps:**
  1. Write failing tests in Rust (`render_state_machine_shows_hover_and_pressed_difference`, `animate_preset_staggers_grid_with_cubic_easing`, `render_state_machine_enforces_pixel_and_step_caps`) and Gateway (`compose_comparison_png_side_by_side`).
  2. Run tests → RED.
  3. Implement Rust tools + Gateway composite review helper + update `DEEPSEEK_INSTRUCTIONS` motion rubric.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(ai-tools): add render_state_machine, animate_preset, and visual reference diff`

### Task 5: Non-Destructive Draft Playback/Preview & Decoupled AI Panel (`E-11`, `E-12`)
- **Wave / Track:** W1 · Track C (Editor) · **Depends On:** None
- **Exclusive Write Scope:** `editor/src/app/{agent-draft.ts,App.tsx,preview.ts,theme.css}`, `editor/src/panels/AgentPanel.tsx`
- **Interfaces:**
  - Remove auto-cancel on `ui.playing`, `ui.preview`, and inspector tab switch when `draft.phase === 'ready'` (keep edit guards active so document cannot be mutated while draft is pending).
  - Add Before/After toggle button (`peekOriginal`) on the ready draft card (temporarily displays pre-draft preview snapshot or toggles comparison).
  - Add a **Split / Dock AI Panel** toggle so users can view Design Inspector and AI Agent side by side on wide viewports (`>= 1280px`) without losing draft state.
- **Steps:**
  1. Write failing RTL/Vitest tests in `editor/test/agent-panel.test.tsx`: `ready_draft_survives_timeline_play_and_scrub`, `ready_draft_survives_preview_mode_toggle`, `ready_draft_survives_switching_to_design_tab`, `docked_split_shows_design_and_agent_together`.
  2. Run `pnpm --filter @vbie/editor test` → RED.
  3. Update `agent-draft.ts`, `AgentPanel.tsx`, `App.tsx`, and `theme.css` preserving all interaction/exit-path rules.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): allow live playback/preview on AI drafts and split Design/AI layout`

### Task 6: Selection-Aware Prompt Scoping, Turn Checkpoints & Canvas Reference Overlay (`E-13`, `E-14`)
- **Wave / Track:** W1 · Track C (Editor) · **Depends On:** `T-05`
- **Exclusive Write Scope:** `editor/src/panels/{AgentPanel.tsx,AgentChatTurn.tsx}`, `editor/src/viewport/{Viewport.tsx,overlay.ts}`, `editor/src/store/ui.ts`
- **Interfaces:**
  - Composer displays live selection context pill (`Editing: 2 selected (Btn_ThankYou, Btn_Denied)` + toggle `"Scope to selection"` injected into prompt metadata).
  - Each accepted turn stores its history depth / document snapshot hash so users can click **"Restore before this turn"** cleanly via undo steps.
  - `ui.referenceOverlay: { url, opacity, visible, x, y, scale } | null` rendered in `Viewport` overlay (never modifies `.vbie` document) with quick opacity slider & `⇧R` toggle.
- **Steps:**
  1. Write failing tests: `selection_scope_chip_forwards_selected_ids_to_prompt`, `turn_checkpoint_restores_prior_document_state`, `reference_overlay_toggles_without_mutating_doc`.
  2. Run tests → RED.
  3. Implement selection chip, checkpoint restore, and viewport overlay chrome.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add AI selection scoping, turn checkpoints, and reference overlay`

---

## Wave 2 — Agent Gateway Streaming, Compaction & Multi-Provider (`T-07`–`T-10`)

### Task 7: Real-Time SSE/NDJSON Streaming for LLM Deltas & Reasoning (`E-07`)
- **Wave / Track:** W2 · Track A (Gateway + Editor) · **Depends On:** `T-05`
- **Exclusive Write Scope:** `packages/agent-gateway/src/{stream.ts,providers.ts,gateway.ts}`, `editor/src/core/agent-client.ts`, `editor/src/panels/AgentChatTurn.tsx`
- **Interfaces:**
  - Add streaming SSE parsers for DeepSeek Responses API, OpenAI Responses, Anthropic Messages, and Gemini Interactions emitting `{ type: "delta", channel: "reasoning" | "assistant", text }` and `{ type: "usage", ... }`.
  - `AgentChatTurn` renders collapsible live streaming reasoning/status ticker with immediate abort propagation.
- **Steps:**
  1. Write failing gateway & editor tests with fake chunked SSE streams (including mid-stream abort, malformed SSE lines, and size caps).
  2. Run `pnpm --filter @vbie/agent-gateway test && pnpm --filter @vbie/editor test` → RED.
  3. Implement `stream.ts`, wire streaming into `providers.ts` / `gateway.ts`, and consume `delta` events in `agent-client.ts` & `AgentChatTurn.tsx`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(agent-gateway): stream live LLM reasoning and assistant deltas over NDJSON`

### Task 8: Context Compaction, Prompt Caching & Adaptive Reasoning Routing (`E-08`, `E-09`, `E-06`)
- **Wave / Track:** W2 · Track A (Gateway) · **Depends On:** `T-07`, `T-04`
- **Exclusive Write Scope:** `packages/agent-gateway/src/{compaction.ts,routing.ts,providers.ts}`, `packages/agent-gateway/eval/*`
- **Interfaces:**
  - `compactTranscript(transcript)`: replaces superseded `get_document_summary` / `query_nodes` outputs with `"[superseded by newer snapshot at step N]"`, and strips base64 images older than the last 2 review turns.
  - `selectReasoningEffort(baseEffort, stepKind)`: downgrades `high`/`max` → `low`/`none` on `validate`-only or simple retry turns; enables provider cache markers on static system prompt + tool definitions.
  - Extend `eval/suite.json` with a multi-button neon grid prompt + motion-delta assertion (verifying pixel difference between `t=0` and `t=mid` exceeds threshold).
- **Steps:**
  1. Write failing tests: `compaction_prunes_stale_summaries_and_old_pngs`, `adaptive_routing_lowers_effort_for_final_validate`, `eval_suite_checks_motion_contrast`.
  2. Run tests → RED.
  3. Implement `compaction.ts`, `routing.ts`, integrate into `ProviderPlanner`, and update `eval`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `perf(agent-gateway): add transcript compaction, prompt caching, and adaptive reasoning`

### Task 9: Unified Multi-Provider BYOK Backend & Usage Telemetry (`E-10` — Gateway)
- **Wave / Track:** W2 · Track B (Gateway) · **Depends On:** `T-07`
- **Exclusive Write Scope:** `packages/agent-gateway/src/{provider_config.ts,gateway.ts,providers.ts}`
- **Interfaces:**
  - Add `/v1/agent/run` support for browser-supplied BYOK across `deepseek`, `openai`, `anthropic`, `gemini`, and `openai-compatible` (validated HTTPS or loopback base URL, strict SSRF block on private LAN IPs except localhost).
  - Emit normalized `{ inputTokens, outputTokens, cachedTokens, elapsedMs }` in `usage` events for every provider.
- **Steps:**
  1. Write failing tests: `byok_routes_openai_anthropic_gemini_and_custom_base_url`, `custom_base_url_blocks_ssrf_metadata_ips`, `usage_events_emitted_per_step`.
  2. Run tests → RED.
  3. Implement `provider_config.ts` and wire into `gateway.ts` & `providers.ts`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(agent-gateway): support multi-provider BYOK and per-step token telemetry`

### Task 10: Multi-Provider Settings UI & Live Token/Cost Meter (`E-10` — Editor)
- **Wave / Track:** W2 · Track B (Editor) · **Depends On:** `T-09`
- **Exclusive Write Scope:** `editor/src/core/agent-settings.ts`, `editor/src/panels/{AgentSettingsDialog.tsx,AgentPanel.tsx,AgentChatTurn.tsx,agent-panel.css}`
- **Interfaces:**
  - Provider dropdown (`Offline demo`, `DeepSeek`, `OpenAI`, `Anthropic`, `Gemini`, `Custom OpenAI-compatible`), per-provider model picker + optional custom base URL, masked BYOK storage per provider.
  - Per-turn footer chip in `AgentChatTurn`: `14.2s · 18.4k in / 2.1k out · ~$0.012`.
- **Steps:**
  1. Write failing tests in `editor/test/agent-settings.test.tsx` and `agent-panel.test.tsx`.
  2. Run tests → RED.
  3. Update `agent-settings.ts`, `AgentSettingsDialog.tsx`, `AgentPanel.tsx`, and `AgentChatTurn.tsx`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add multi-provider AI settings UI and token/cost telemetry badge`

---

## Wave 3 — Editor UX/UI Polish & Direct Canvas Manipulation (`T-11`–`T-16`)

### Task 11: Layers Panel Pro — Icons, Eye/Lock, Search, Range-Select & Full Context Menu (`E-15`)
- **Wave / Track:** W3 · Track A (Core + Editor) · **Depends On:** None
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{inspect.rs,io.rs}`, `editor/src/panels/{LayersPanel.tsx,layers.ts}`, `editor/src/store/ui.ts`, `editor/src/app/theme.css`
- **Interfaces:**
  - Store per-node `locked: number[]` in `.vbie.json` `editor` block (zero `minRuntime` bump) and `hidden` state (skipped in hit-test/selection when locked; hidden toggle via `opacity`/visibility flag in core).
  - `LayersPanel`: crisp SVG type icons, hover/active Eye (👁) & Lock (🔒) buttons, search/filter input (`name`, `type`, `animated`), `Shift+Click` range select, full right-click menu (`Rename`, `Duplicate`, `Delete`, `Group`, `Ungroup`, `Hide/Show`, `Lock/Unlock`, `Use as mask`, `Collapse All`).
- **Steps:**
  1. Write failing tests: `layers_search_filters_preserving_ancestors`, `shift_click_selects_contiguous_range`, `locked_node_ignored_by_canvas_hit_test`, `context_menu_duplicates_and_groups_in_one_undo`.
  2. Run tests → RED.
  3. Implement core lock/visibility helpers + `LayersPanel.tsx` upgrades.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): upgrade Layers panel with icons, hide/lock, search, and context menu`

### Task 12: Clean SVG Toolbar, Undo/Redo, Zoom Menu, View Toggles & Unsaved Guard (`E-16`)
- **Wave / Track:** W3 · Track B (Editor) · **Depends On:** None
- **Exclusive Write Scope:** `editor/src/app/{Toolbar.tsx,icons.tsx,App.tsx,theme.css}`, `editor/src/io/files.ts`, `editor/src/viewport/overlay.ts`
- **Interfaces:**
  - Dedicated crisp inline SVG icon library (`icons.tsx`) replacing emojis and verbose button labels.
  - Toolbar adds Undo/Redo buttons (with disabled states), Zoom % dropdown (`Fit`, `50%`, `100%`, `200%`), View popover (`Rulers`, `Pixel Grid`, `Outline Mode`, `Show Bones`, `Show Constraints`, `Show Hitboxes`).
  - Track `savedDocRevision` vs `core.docRevision` → display dirty dot `•` next to filename, guard `Open` / `beforeunload`, and add open re-entrancy guard (`BACKLOG.md` §6 P1).
- **Steps:**
  1. Write failing tests: `dirty_indicator_clears_on_save_and_guards_open`, `open_reentrancy_blocks_double_click`, `zoom_menu_sets_exact_camera_scale`, `view_toggles_hide_bones_overlay`.
  2. Run tests → RED.
  3. Implement `icons.tsx`, updated `Toolbar.tsx`, dirty guard in `files.ts`/`App.tsx`, and rulers/grid overlay.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): redesign SVG toolbar with undo/redo, zoom/view controls, and unsaved guard`

### Task 13: Alignment, Distribution, Smart Spacing Guides & Snapping Fixes (`E-17`)
- **Wave / Track:** W3 · Track C (Editor) · **Depends On:** None
- **Exclusive Write Scope:** `editor/src/panels/{AlignBar.tsx,DesignPanel.tsx}`, `editor/src/tools/snap.ts`, `editor/src/viewport/overlay.ts`
- **Interfaces:**
  - `AlignBar` at top of `DesignPanel`: Align Left / Center H / Right / Top / Center V / Bottom + Distribute H / Distribute V (single selection aligns to parent/artboard; multi-selection aligns to selection bounds) in 1 undo step.
  - `Alt/Option` hover smart distance lines (px readout between selected node and hovered sibling/artboard).
  - Fix all 4 snapping bugs from `BACKLOG.md` §6 (epsilon comparison `1e-4`, `Shift` proportional resize guide line, free-axis guide span under `Shift` lock, full unit test suite).
- **Steps:**
  1. Write failing tests in `editor/test/snap.test.ts` and `editor/test/align.test.ts`.
  2. Run tests → RED.
  3. Fix `snap.ts`, implement `AlignBar.tsx` + `Alt` distance overlay.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add alignment/distribution bar, Alt smart spacing, and snapping fixes`

### Task 14: Direct Canvas Handles (Gradient, Pivot, Corner Radius, Vertex Convert) & Path Booleans (`E-18`)
- **Wave / Track:** W3 · Track D (Core + Editor) · **Depends On:** `T-13`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{boolean_ops.rs,command.rs}`, `editor/src/tools/{select.ts,vertex.ts,gradient_handles.ts,handles.ts}`
- **Interfaces:**
  - Canvas gizmos (all using `LiveEdit` with complete exit-path discipline): draggable linear/radial gradient start/end/center handles, corner-radius inner dots, and origin/pivot crosshair handle (compensating `x`/`y` so visual pose holds).
  - Vertex tool: double-click or toggle Straight ↔ Mirrored ↔ Asymmetric ↔ Disconnected handle mode.
  - Core `Command::BooleanOp { ids, op: Union | Subtract | Intersect | Exclude }` producing a single `PointsPath` in 1 undo step (bounded vertex count).
- **Steps:**
  1. Write failing tests: `gradient_handle_drag_is_one_undo_step`, `pivot_drag_preserves_world_position`, `vertex_converts_straight_to_cubic`, `boolean_union_and_subtract_produce_valid_path`.
  2. Run tests → RED.
  3. Implement `boolean_ops.rs` + canvas handles & vertex mode switcher.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add direct canvas gradient/pivot/radius handles, vertex modes, and path booleans`

### Task 15: Multi-Artboard Authoring & Assets / Swatches Panel (`E-19`)
- **Wave / Track:** W3 · Track A (Core + Editor) · **Depends On:** `T-11`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{artboard.rs,doc.rs,swatches.rs}`, `editor/src/panels/{AssetsPanel.tsx,LayersPanel.tsx}`, `editor/src/viewport/Viewport.tsx`
- **Interfaces:**
  - Core supports `activeArtboard` switching, `Command::AddArtboard { name, width, height, x, y }`, and multi-artboard canvas rendering/selection.
  - `AssetsPanel` (tab beside Layers): lists Document Color Swatches (create, apply to selection, batch update linked colors), Fonts, and Images with usage counts and delete-unused cleanup.
- **Steps:**
  1. Write failing tests: `add_second_artboard_and_draw_both`, `switch_active_artboard_edits_second_artboard`, `swatch_update_propagates_in_one_undo`.
  2. Run tests → RED.
  3. Implement multi-artboard commands/queries + `AssetsPanel.tsx`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add multi-artboard authoring and Assets/Swatches panel`

### Task 16: Command Palette (`⌘K`) & Action Registry (`E-35`)
- **Wave / Track:** W3 · Track B (Editor) · **Depends On:** `T-12`
- **Exclusive Write Scope:** `editor/src/app/{CommandPalette.tsx,commands.ts,shortcuts.ts,App.tsx}`
- **Interfaces:**
  - Typed `EditorAction` registry with fuzzy search, shortcut hints, and contextual enablement (tools, align, mask, boolean ops, add effect, view toggles, export, AI quick prompts on selection).
  - Opens with `⌘K`/`Ctrl+K`, closes on `Esc`/blur/execute, ignores editable targets properly.
- **Steps:**
  1. Write failing tests: `palette_opens_on_mod_k_filters_and_executes_action`, `palette_disabled_actions_not_run_in_preview`.
  2. Run tests → RED.
  3. Implement `commands.ts` & `CommandPalette.tsx`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add fuzzy Command Palette (Cmd+K)`

---

## Wave 4 — Engine Perf, Memory, Runtime P1 Fixes & Multi-Effect Stack v1.6 (`T-17`–`T-22`)

### Task 17: Incremental Rebuild & Dirty-Subtree Diffing in `vbie-editor-core` (`E-26`)
- **Wave / Track:** W4 · Track A (Core) · **Depends On:** None
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{editor.rs,preview.rs,doc.rs}`, `core/crates/vbie-editor-wasm/src/lib.rs`
- **Interfaces:**
  - Track dirty flags (`TransformOnly`, `PaintOnly`, `Structure`, `Animation`, `Assets`) per command batch; skip full runtime rebuild + image re-upload when only transforms/paints/keyframes changed.
  - Add micro-benchmark test asserting 300-node live scrub stays `< 1.0 ms` per frame in release core.
- **Steps:**
  1. Write failing tests: `transform_only_edit_reuses_runtime_and_images`, `structural_edit_triggers_rebuild`, `rollback_invalidates_dirty_state_cleanly`.
  2. Run tests → RED.
  3. Implement dirty-flag incremental preview updates in `preview.rs` & `editor.rs`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `perf(editor-core): add incremental preview rebuild and dirty-flag tracking`

### Task 18: Memory & Allocation Optimization Across Runtime & Web Replayer (`E-27`)
- **Wave / Track:** W4 · Track B (Runtime + Web) · **Depends On:** None
- **Exclusive Write Scope:** `core/crates/vbie-runtime/src/{trim.rs,dash.rs,cubic.rs}`, `runtimes/web/src/{replayer.ts,layer_pool.ts}`
- **Interfaces:**
  - Reuse scratch buffers in `trim` and `dash` (zero per-frame heap `Vec` growth after warmup); bound cubic chord tables strictly below budget before allocation (`BACKLOG.md` §1 P1).
  - Emit `FREE_PATH` on editor rebuild / path eviction; add idle-shrink & try/finally `ctx.restore()` balance guard in Web `layer_pool.ts` (`BACKLOG.md` §7/§9 P2).
- **Steps:**
  1. Write failing tests: `cubic_chord_table_stays_within_memory_cap`, `replayer_frees_paths_after_rebuild`, `layer_pool_shrinks_and_balances_on_draw_error`.
  2. Run tests → RED.
  3. Implement scratch buffers, chord caps, path cleanup, and shrinking pool.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `perf(runtime): bound cubic chord memory, eliminate trim/dash allocs, and GC replayer paths/layers`

### Task 19: Critical Runtime Interaction Fixes — Fast Click, Trigger Queue & Hit Occlusion (`E-28`)
- **Wave / Track:** W4 · Track C (Runtime + Scenarios) · **Depends On:** None
- **Exclusive Write Scope:** `core/crates/vbie-runtime/src/state_machine/*`, `core/crates/vbie-runtime/src/hit.rs`, `fixtures/scenarios/*`
- **Interfaces:**
  - Ordered sub-step pointer processing inside `advance()` so a same-frame `Down` + `Up` transitions through `Pressed` and fires `press` event.
  - Trigger buffering across non-interruptible mixes (1 queued slot per trigger name, consumed when mix finishes or cleared on `reset`).
  - Occlusion-, opacity-, and clip/artboard-aware hit testing (top-most visible clipped target wins unless marked pass-through).
- **Steps:**
  1. Add new scenario fixtures (`button-fast-click.json`, `button-trigger-mix.json`, `button-occlusion.json`) and failing tests across Rust, `@vbie/web`, and `vbie_flutter`.
  2. Run tests → RED.
  3. Implement sub-step pointer evaluation, trigger queue, and occluded/clipped hit testing in `vbie-runtime` (keep `fixtures/scenarios/button.json` byte-identical!).
  4. Generate new scenario goldens via `VBIE_UPDATE_GOLDEN=1` ONLY for the 3 new scenarios; verify byte-identical parity on Rust/TS/Dart; run `scripts/check-all.sh` → GREEN.
- **Commit:** `fix(runtime): fix instant-click Pressed skip, trigger buffering, and hit-test occlusion/clip`

### Task 20: Production Hardening — `wasm-opt`, `cargo-fuzz`, Layer Gate & Real-Device Benchmarks (`E-30`)
- **Wave / Track:** W4 · Track D (CI / Security / Perf) · **Depends On:** None
- **Exclusive Write Scope:** `.github/workflows/ci.yml`, `scripts/{build-wasm.sh,check-all.sh,check-layers.sh,bench-grid.mjs}`, `core/fuzz/*`, `docs/adr/0002-p0-spike-results.md`
- **Interfaces:**
  - Enable `wasm-opt -Oz` + CI `wasm-pack` caching; record before/after `.wasm` gzip size.
  - Add automated `scripts/check-layers.sh` (verifying `cargo tree` layer rules + TS boundary check) wired into `scripts/check-all.sh` and CI.
  - Add `core/fuzz` targets (`fuzz_binary_read`, `fuzz_json_read`, `fuzz_draw_decode`, `fuzz_svg_import`) with bounded smoke run in CI.
  - Add reproducible 10-player / 50-player grid benchmark page & script for browser + Flutter real-device measurement.
- **Steps:**
  1. Write failing layer-check test + fuzz smoke harnesses.
  2. Implement `check-layers.sh`, `core/fuzz`, `wasm-opt` integration, and `bench-grid`.
  3. Run `scripts/check-all.sh` → GREEN; record measured results in ADR-0002.
- **Commit:** `chore(ci): enable wasm-opt, layer-dependency gate, cargo-fuzz targets, and grid benchmark`

### Task 21: Format `1.6` Multi-Effect Stack Across Core, Draw List, Web & Flutter (`E-20` — Core/Runtimes)
- **Wave / Track:** W4 · Track A (Format + All Runtimes) · **Depends On:** `T-17`, `T-18` *(exclusive `spec/registry.json` lock)*
- **Exclusive Write Scope:** `spec/registry.json`, `core/crates/{vbie-schema,vbie-format,vbie-draw,vbie-runtime,vbie-raster}/*`, `runtimes/{web,flutter}/*`, `fixtures/multi-effects.vbie.json`, `docs/adr/0012-multi-effect-stack.md`
- **Interfaces:**
  - Registry `900–919` (`DropShadow`, `InnerShadow`, `LayerBlur`, `OuterGlow`, `BackgroundBlur`), non-skippable (`minRuntime: 1.6`), keeping v1.5 scalar effects untouched.
  - Draw list v1.6 opcodes + `MAX_EFFECTS_PER_NODE = 8`, `MAX_BLUR_RADIUS = 64`.
  - Parity renderers in `vbie-raster`, `@vbie/web`, and `vbie_flutter` + canonical fixture `fixtures/multi-effects.vbie.json` with image goldens.
- **Steps:**
  1. Write ADR-0012, update `spec/registry.json`, run `cargo run -p vbie-codegen`.
  2. Write failing Rust/Web/Flutter tests (including pre-P3 CLI rejection of `minRuntime: 1.6` and `MAX_EFFECTS_PER_NODE` cap).
  3. Implement emitter + 3 renderers + generate goldens for `multi-effects.vbie.json`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(format): add v1.6 multi-effect stack (shadows, blur, glow, backdrop blur) across all runtimes`

### Task 22: Static-Layer Effect Cache, `vbie-gpu` Prototype & Editor Multi-Effect Inspector (`E-20`, `E-29`)
- **Wave / Track:** W4 · Track A (GPU + Editor) · **Depends On:** `T-21`
- **Exclusive Write Scope:** `runtimes/web/src/effect_cache.ts`, `core/crates/vbie-gpu/*`, `editor/src/panels/LayerEffect.tsx`, `docs/adr/0013-gpu-renderer.md`
- **Interfaces:**
  - `@vbie/web`: LRU offscreen bitmap cache (`<= 64 MiB`) for static nodes with Blur/Shadow/Glow effects → 8 neon buttons stay smooth 60fps.
  - `editor/src/panels/LayerEffect.tsx`: add/reorder/toggle/delete multi-effect stack UI with Animate ◆ toggles for radius, offset, spread, and color.
  - `core/crates/vbie-gpu` (isolated optional crate, zero runtime crate depends on it): `wgpu` draw-list replayer prototype verified against core fixtures + perf comparison in ADR-0013.
- **Steps:**
  1. Write failing tests for LRU cache eviction/invalidation, multi-effect UI add/reorder/undo, and `vbie-gpu` headless render test (feature-gated cleanly if no GPU in CI).
  2. Implement `effect_cache.ts`, upgraded `LayerEffect.tsx`, and `vbie-gpu` crate.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(renderer): add web effect bitmap cache, multi-effect inspector, and vbie-gpu crate`

---

## Wave 5 — Pro Motion Timeline, Rigging Gizmos/Mesh & State Machine Extras (`T-23`–`T-26`)

### Task 23: Pro Timeline — Dope Sheet Summary, Work Area, Keyframe Copy/Paste & Animate-Mode Fixes (`E-23` — Part 1)
- **Wave / Track:** W5 · Track A (Core + Editor) · **Depends On:** `T-17`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/{keyframe_edit.rs,clip.rs,place.rs,transform.rs}`, `editor/src/panels/{Timeline.tsx,TimelineRows.tsx,timeline-model.ts}`
- **Interfaces:**
  - Core commands: `Command::ScaleKeyframes { ids, anchor, factor }`, `Command::CopyKeyframes` / `PasteKeyframes`, and option to preserve keyframes on node duplicate/paste (`BACKLOG.md` §11).
  - Fix `BACKLOG.md` §6 Animate-mode bugs: shapes created under animated parent inherit posed transform; `group`/`ungroup`/`place` compensate keyframes; multi-node rotation supports 360° turns.
  - Timeline UI: collapsible Group summary diamonds, `Alt`-drag time stretch, draggable Work Area `[In .. Out]` loop bar.
- **Steps:**
  1. Write failing Rust & Editor tests for every command and Animate-mode regression.
  2. Implement core keyframe/reparent math + Timeline Dope Sheet & Work Area UI.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(timeline): add dope sheet summary, work area loop, keyframe copy/stretch, and Animate-mode fixes`

### Task 24: Global Value/Speed Graph Editor, Easing Presets, Onion Skinning & Motion Paths (`E-23` — Part 2)
- **Wave / Track:** W5 · Track B (Editor) · **Depends On:** `T-23`
- **Exclusive Write Scope:** `editor/src/panels/{GraphEditor.tsx,graph.ts}`, `editor/src/viewport/{onion_skin.ts,overlay.ts}`
- **Interfaces:**
  - Expandable multi-keyframe Value Graph / Speed Graph canvas synced to Timeline ruler zoom/scroll + preset library (`Ease Out Expo`, `Back Out`, `Spring Snappy`, `Spring Bouncy`).
  - Toggleable **Onion Skinning** (renders `-2/-1/+1/+2` ghost frames tinted blue/green in Viewport overlay) and **Motion Path** curve with editable spatial dots on canvas.
- **Steps:**
  1. Write failing tests for graph curve projection, handle drag undo, preset apply, and onion-skin frame sampling.
  2. Implement upgraded `GraphEditor.tsx` + `onion_skin.ts` + motion path overlay.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add global value graph, easing presets, onion skinning, and motion paths`

### Task 25: Rigging Pro — Canvas Gizmos, Weight Brush, IK Pole Targets & Format `1.7` Mesh (`0x14 VERTICES`) (`E-24`)
- **Wave / Track:** W5 · Track C (Format + All Runtimes + Editor) · **Depends On:** `T-21` *(exclusive `spec/registry.json` lock)*
- **Exclusive Write Scope:** `spec/registry.json`, `core/crates/{vbie-schema,vbie-draw,vbie-runtime,vbie-raster,vbie-editor-core}/*`, `runtimes/{web,flutter}/*`, `editor/src/tools/{bone.ts,weight_brush.ts}`, `fixtures/mesh-rig.vbie.json`, `docs/adr/0014-mesh-and-sm-extras.md`
- **Interfaces:**
  - Format `1.7` adds `IKConstraint.poleTargetId`, `Mesh` / `TriangleIndices` on `Image`/`Shape`, and draw-list opcode `0x14 VERTICES` (capped at `4096` verts / `8192` tris) replayed identically in `vbie-raster`, `@vbie/web`, and `vbie_flutter`.
  - Editor adds post-creation Bone tip/angle drag handles, Constraint canvas gizmos (`distance`/`pathOffset`/pole target), and interactive Weight Brush tool.
- **Steps:**
  1. Write ADR-0014 §Mesh, update `spec/registry.json`, run codegen.
  2. Write failing Rust/Web/Flutter/Editor tests + `fixtures/mesh-rig.vbie.json`.
  3. Implement mesh LBS deformation, `0x14 VERTICES` replay across all 3 runtimes, and canvas gizmos/brush.
  4. Generate goldens for `mesh-rig.vbie.json` and run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(rig): add v1.7 triangle/image mesh deformation, IK pole targets, and canvas rig gizmos`

### Task 26: State Machine Extras — 2D Blend, Additive Layers, Keyboard Listeners & Live Graph Debug (`E-25`)
- **Wave / Track:** W5 · Track D (Format + All Runtimes + Editor) · **Depends On:** `T-19`, `T-25` *(exclusive `spec/registry.json` lock)*
- **Exclusive Write Scope:** `spec/registry.json`, `core/crates/vbie-runtime/src/state_machine/*`, `runtimes/{web,react,flutter}/*`, `editor/src/panels/{StateGraph.tsx,SmInspector.tsx}`, `fixtures/scenarios/sm-blend2d.json`
- **Interfaces:**
  - Format `1.7` (skippable `400–499` extensions): `Blend2DState` (Delaunay/inverse-distance 2D weight solver), `Layer.layerBlend` (`override`/`additive`), and `KeyboardListener` (`keyCode` + `down`/`up` forwarded from Web/React/Flutter).
  - `StateGraph`: live transition progress bar on active edges, firing event flash indicator, and Solo/Force State button in Preview mode.
- **Steps:**
  1. Append ADR-0014 §StateMachine, update `spec/registry.json`, run codegen.
  2. Write failing scenario tests across Rust/Web/React/Flutter + Editor `StateGraph` tests.
  3. Implement 2D blend, additive pose compose, keyboard forwarding, and live graph debug visuals.
  4. Generate goldens for `sm-blend2d.json` and run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(state-machine): add 2D blend states, additive layers, keyboard listeners, and live graph debug`

---

## Wave 6 — Rive-Class Components, ViewModels, Auto Layout & DevX Handoff (`T-27`–`T-32`)

### Task 27: Format `1.8` Reusable Components (Nested Artboards) & ViewModel Data Binding — Core (`E-21` — Part 1)
- **Wave / Track:** W6 · Track A (Format + Core/FFI/WASM) · **Depends On:** `T-26` *(exclusive `spec/registry.json` lock)*
- **Exclusive Write Scope:** `spec/registry.json`, `core/crates/{vbie-schema,vbie-format,vbie-runtime,vbie-ffi,vbie-wasm,vbie-editor-core}/*`, `docs/adr/0015-components-viewmodel-layout.md`
- **Interfaces:**
  - Registry `800–899`: `ComponentInstance` (references target `Artboard`, cycle-rejected, `MAX_COMPONENT_DEPTH = 16`, forwards pointer/state machine), `ViewModel`, `ViewModelProperty` (`string`/`number`/`bool`/`color`/`trigger`), `PropertyBinding`.
  - Core API (`vbie_vm_set_*` / `vbie_vm_get_*` across FFI + WASM + keep-alive table) updates bound text, colors, numbers, visibility, and nested SM inputs deterministically.
- **Steps:**
  1. Write ADR-0015 §Components & ViewModel, update `spec/registry.json`, run codegen.
  2. Write failing Rust/FFI/WASM tests (including cycle attack, depth > 16 rejection, 8-button component grid scenario).
  3. Implement component instancing + ViewModel binding evaluator in `vbie-runtime`, FFI, WASM, and `vbie-editor-core`.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(core): add v1.8 reusable components and ViewModel data binding`

### Task 28: Components & ViewModel Parity on Web, React, Flutter & Editor UI (`E-21` — Part 2)
- **Wave / Track:** W6 · Track A (Runtimes + Editor) · **Depends On:** `T-27`
- **Exclusive Write Scope:** `runtimes/{web,react,flutter}/*`, `editor/src/panels/{ComponentsPanel.tsx,ViewModelPanel.tsx}`, `fixtures/components-vm.vbie.json`
- **Interfaces:**
  - Expose identical `viewModel()` handle API on `@vbie/web`, `@vbie/react`, and `vbie_flutter` (with pre-load queue).
  - Editor: "Convert to Component" action, instantiate Component from Assets, and `ViewModelPanel` to define/bind properties and override per-instance values live in Design & Preview.
- **Steps:**
  1. Write failing cross-runtime parity tests (`fixtures/components-vm.vbie.json`) and Editor RTL tests.
  2. Implement Web/React/Flutter `viewModel` bindings + Editor UI panels.
  3. Generate `components-vm` goldens and verify byte-identical parity; run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(runtimes,editor): expose ViewModel & Component APIs across Web, React, Flutter, and Editor`

### Task 29: Format `1.8` Auto Layout / Responsive Flex Engine (`E-22`)
- **Wave / Track:** W6 · Track B (Format + Core + Editor) · **Depends On:** `T-27` *(exclusive `spec/registry.json` lock)*
- **Exclusive Write Scope:** `spec/registry.json`, `core/crates/vbie-runtime/src/layout/*`, `core/crates/vbie-editor-core/src/layout_edit.rs`, `editor/src/panels/LayoutSection.tsx`, `fixtures/auto-layout.vbie.json`
- **Interfaces:**
  - Registry `700–799`: `LayoutContainer` (`row`/`column`, `gap`, `padding[4]`, `alignItems`, `justifyContent`, `wrap`), `LayoutSizing` (`fixed`/`hug`/`fill`, `min/max`, `grow`).
  - Pure Rust deterministic Flex layout pass runs in `vbie-runtime` before transform/emit (recomputes automatically on `setText` or viewport resize so icon+label buttons hug text identically across Rust/Web/Flutter!).
- **Steps:**
  1. Append ADR-0015 §AutoLayout, update `spec/registry.json`, run codegen.
  2. Write failing tests (dynamic text resize, nested flex, zero/NaN viewport bounds, hostile depth cap) across Rust/Web/Flutter + Editor `LayoutSection`.
  3. Implement `vbie-runtime/src/layout/` + `LayoutSection.tsx` + `fixtures/auto-layout.vbie.json` goldens.
  4. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(layout): add v1.8 deterministic Auto Layout flex engine across core and editor`

### Task 30: Preview "Code / Handoff" Tab & `vbie-cli codegen-types` (`E-31`, `E-32`)
- **Wave / Track:** W6 · Track C (CLI + Editor) · **Depends On:** `T-28`
- **Exclusive Write Scope:** `core/crates/vbie-cli/src/codegen_types.rs`, `core/crates/vbie-cli/src/main.rs`, `editor/src/panels/CodeHandoffPanel.tsx`
- **Interfaces:**
  - `vbie-cli codegen-types <file.vbie|.vbie.json> --lang ts|dart --out <path>` emitting zero-dep strongly-typed wrappers for State Machines, Inputs, Events, Text Runs, and ViewModel properties.
  - Editor Preview panel gains a **Code** tab showing live copy-pasteable `@vbie/react`, `@vbie/web`, and `vbie_flutter` integration snippets matching the active document.
- **Steps:**
  1. Write failing tests: CLI generates TS & Dart wrappers that pass `tsc --noEmit` and `dart analyze`; Editor `CodeHandoffPanel` renders exact input/event/VM names.
  2. Implement `codegen_types.rs` and `CodeHandoffPanel.tsx`.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(devx): add Preview Code Handoff snippets and typed TS/Dart controller codegen`

### Task 31: Live Performance & Budget HUD in Editor (`E-33`)
- **Wave / Track:** W6 · Track D (Editor) · **Depends On:** `T-17`
- **Exclusive Write Scope:** `editor/src/viewport/PerfHud.tsx`, `editor/src/app/App.tsx`, `editor/src/app/theme.css`
- **Interfaces:**
  - Compact toggleable Viewport/Preview HUD displaying live rolling FPS, draw call count, active mask/blur/effect pass count, estimated `.vbie` gzip bytes, and `minRuntime` version with yellow/red budget warnings.
- **Steps:**
  1. Write failing RTL tests verifying HUD metrics update from `perfReport` + `validate` without triggering extra per-frame WASM tree queries.
  2. Implement `PerfHud.tsx` and wire toggle in Toolbar View menu & Command Palette.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(editor): add live Performance and Budget HUD`

### Task 32: Direct Figma JSON Import (`E-34`)
- **Wave / Track:** W6 · Track D (Core + Editor) · **Depends On:** `T-29`, `T-21`
- **Exclusive Write Scope:** `core/crates/vbie-editor-core/src/figma_import.rs`, `core/crates/vbie-editor-core/src/tools/mod.rs`, `editor/src/io/figma.ts`, `editor/src/app/Toolbar.tsx`
- **Interfaces:**
  - Pure-Rust Figma REST/Plugin JSON importer (`MAX_FIGMA_BYTES = 8 MiB`, `MAX_FIGMA_NODES = 4096`, `MAX_DEPTH = 64`) mapping `FRAME` (with Auto Layout) → `Group`/`LayoutContainer`, `RECTANGLE`/`ELLIPSE`/`VECTOR` → native shapes, `TEXT` → `Text`/`TextRun`, fills/strokes/gradients, and `EFFECTS` → v1.6 Multi-Effects in 1 undo step.
  - Exposed via Toolbar **Import Figma JSON** and shared `import_figma` AI/MCP tool.
- **Steps:**
  1. Write failing Rust & Editor tests (frame with Auto Layout + rounded neon button + text + drop shadow; hostile nesting/oversize rejection; single undo).
  2. Implement `figma_import.rs`, `editor/src/io/figma.ts`, and wire tool/UI.
  3. Run `scripts/check-all.sh` → GREEN.
- **Commit:** `feat(import): add direct Figma JSON importer preserving native shapes, layout, text, and effects`

---

## Program Close-Out Checklist (After `T-32`)

1. Run final cross-wave independent review across all modified packages (`core`, `runtimes/*`, `editor`, `packages/agent-gateway`, `fixtures`).
2. Verify all 35 rows in `docs/ENHANCEMENTS.md` are `done`, update `docs/HANDOFF.md`, `docs/ROADMAP.md`, `docs/BACKLOG.md`, and archive ledgers to `docs/process/ledgers/`.
3. Publish final results summary HTML page in Vietnamese (`docs/progress/2026-12-xx-v2-enhancements-results.html`) with before/after benchmarks (Neon Button Grid latency, real-device FPS, WASM/FFI binary sizes, coverage).
