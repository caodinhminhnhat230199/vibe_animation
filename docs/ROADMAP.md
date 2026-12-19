# vbie roadmap

The single place that says **what vbie will become, in what order, what is done, and what "done" means for each step**. Any agent or human picking up the project starts here, after `RULES.md`.

- **Status date:** 2026-12-19. P4 and P6 are complete on local `main`. V2 Batch 4 is on `main` with acceptance findings open. P5 workstreams start on product demand. See [V2 tracker and next tasks](ENHANCEMENTS.md) and [P6 results](progress/2026-12-15-p6-results.html).
- **Source of truth:** the architecture spec `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` (§3 feature scope, §7 editor phases, §8 AI agent, §9–11 platforms, §18 opening up, §19 roadmap, §20 risks). Phase designs live in `docs/superpowers/specs/`, plans in `docs/superpowers/plans/`, and decisions in `docs/adr/`.
- **Open items list:** `docs/BACKLOG.md` (deferred fixes, limitations, manual checks), with priorities.
- **Keeping it current:** when a phase or part finishes, update its row, its "Done when" check and the "Next" pointer here, in the same change as the phase's results page.

Legend: ✅ done · 🟡 in progress / next · ⬜ not started · 💤 on demand (not scheduled)

---

## 1. Product goal and success criteria

vbie is a Rive-like interactive animation system that the team owns completely: file format, core, editor and runtimes.

- Designers build animations and interactive state machines in a **Figma-like web editor**, without developers.
- Apps play the exported `.vbie` file **identically on every platform**: Web, React, Flutter, and later iOS/Android native and React Native. This works because one Rust core computes everything and each platform only replays a draw list.
- Animations run **smoothly at the device refresh rate**: 120 fps on ProMotion iPhones, 60 fps on mid-range Android. Core work stays under 1 ms per frame.
- **Old files always play on new runtimes.** New files degrade gracefully on old runtimes, or refuse with a clear error.
- **An AI agent in the editor** helps designers through the same command API they use (P6).
- **The codebase stays maintainable by AI agents** over many changes: layered, documented, tested, gated by CI.

The project fails if:
- the platforms render differently;
- old files break;
- designers still need developers to ship an animation;
- the architecture decays after many agent edits.

## 2. Phase overview

| Phase | Name | Status | Done when | Record |
|---|---|---|---|---|
| P0 | Technical spike | ✅ (fps on real devices still unmeasured) | the same file runs the same on React and Flutter; 120 fps on iPhone; repo, CI, AGENTS, first ADR | ADR-0001, ADR-0002, `docs/progress/2026-12-08-p0-progress.html` |
| P1 | Format v1 + runtimes | ✅ | a hand-written JSON file converts to binary and plays correctly on Web, React and Flutter; goldens green | ADR-0003/0004/0005, `docs/progress/2026-12-09-p1-results.html` |
| P2 | Editor core | ✅ | a designer builds a loading/success animation from scratch and exports `.vbie`, with no developer | ADR-0006, `docs/progress/2026-12-12-p2-results.html` |
| P3a | State machine engine + runtime APIs | ✅ | a button with idle/hover/pressed/success runs on Web, React and Flutter, driven only by `fireTrigger` and pointer input, and identical everywhere | ADR-0007, `docs/progress/2026-12-12-p3-progress.html` |
| P3b | State machine editor | ✅ | the same button is built from an empty file in the editor UI and plays in both galleries | ADR-0007 (`## P3b — Editor`), `docs/progress/2026-12-12-p3-progress.html` |
| P3c | Masks + P3 close-out | ✅ | alpha/luminance masks render identically on all runtimes and are editable; P3 results page | ADR-0007 (`## P3c — Masks`), `docs/progress/2026-12-14-p3-results.html` |
| P4 | Text + rig | ✅ | a character with bones and constraints runs identically on every runtime; text renders identically | ADR-0008, `docs/progress/2026-12-15-p4-results.html` |
| P5 | Expansion and opening up | 💤 | per workstream (§6 below) | spec §19 |
| P6 | AI agent in the editor | ✅ (7/7 tasks, fixed offline suite passed) | a designer describes an animation in words, the agent drafts it correctly in more than 50% of cases, and the designer refines it by hand | ADR-0009, `docs/progress/2026-12-15-p6-results.html` |

**Order:** P3 done (P3a, P3b, P3c) → **P4 ✅ (P4a ✅ → P4b ✅ → P4c ✅)** → **P6 ✅ (AI agent)**. P5 workstreams start only when a real product needs them.

---

## 3. Done phases (what exists today)

### P0 — spike ✅
- A minimal Rust core emits a draw list, replayed on React (WASM) and Flutter (FFI, iOS and Android).
- Repo skeleton, CI workflow (runs on GitHub since 2026-12-14), AGENTS.md, ADR-0001.
- **Gap:** real-device fps was never measured. All rows in ADR-0002 still say pending. See BACKLOG §9 and §10.

### P1 — format v1 + runtimes ✅
- `spec/registry.json` and codegen produce Rust, TS and Dart.
- Binary `.vbie` and JSON `.vbie.json` with lossless conversion, limits for hostile input, and forward-compatible skipping.
- Features:
  - shapes: rect, ellipse, polygon, star, path, image, group, origin;
  - paint: solid, linear/radial gradients, stroke, dash, trim, fill rule;
  - composition: clip, blend modes, group opacity;
  - animation: keyframes on every number, color and path property; hold, linear, cubic, elastic and spring easing; loop, ping-pong and speed.
- Draw list v1 with 15 opcodes. `vbie-raster` is the reference renderer. Image conformance runs on TS (`@napi-rs/canvas`) and Dart (PictureRecorder).
- Runtimes: `@vbie/web` (Canvas2D, shared ticker, zero-copy WASM), `@vbie/react`, `vbie_flutter` (dart:ui, FFI, SPM and CocoaPods).
- CLI: `validate`, `convert`, `dump`, `render-png`. Galleries on web and Flutter.

### P2 — editor core ✅
- Web editor (Vite + React 19, Figma-like). The document lives in WASM (`vbie-editor-core`). Every edit is a JSON command with exact undo, grouped into transactions.
- Canvas: pan, zoom, select, transform.
- Drawing: shape tools, pen tool and vertex editing, snapping.
- Layers: rename, reorder, group and ungroup, duplicate.
- Design panel: transform, opacity, blend, radius, fill, stroke, gradients and stops, trim, dash.
- Import and clipboard: SVG import (usvg, hostile-input bounded), copy and paste.
- Animation: Design/Animate modes (editing in Animate mode sets keyframes), timeline, keyframe rows, graph easing editor, ◆ keyframe toggles, playback.
- Files: save `.vbie.json` with an editor block; export `.vbie`.
- AI foundations: `command_schema` (schemars), `summary`, `render_frame` (PNG), and the `keyed` command so the agent can animate the same way the UI does.
- Fixture `loading-success` built purely from commands; goldens on three runtimes.

### P3a — state machine engine ✅
- Format group 400–499: StateMachine, Layer, Entry/Any/Exit/Animation/Blend1D states, transitions with conditions, exit time and cross-fade, Bool/Number/Trigger inputs, Listeners with actions, Events, EventKey, StateEvent. The group is skippable, so 1.0 runtimes still play these files' first animation.
- Engine: at most one transition per layer per advance, frame-rate-independent mixing with no pop on interrupt, Blend1D, triggers, deterministic events (cap 64), pointer hit testing in core (Shape, Group, Image), and budgets against hostile files.
- APIs, the same on every runtime:
  - FFI and WASM;
  - `@vbie/web`: `setBool`, `setNumber`, `fireTrigger`, `getBool`, `getNumber`, `inputs`, `reset`, `pointer`, `on('event')`, with DOM pointer forwarding;
  - `@vbie/react`: `onEvent`, handle, `useVbie`, pre-load queue;
  - Flutter: controller, Listener/MouseRegion, `onEvent`, pre-load queue.
- The scenario conformance (`fixtures/scenarios/button.json`, 11 steps) is byte-identical on Rust, TS and Dart. Both galleries have a clickable button and a "Fire success" control.

### P3b — state machine editor ✅
- Core queries `stateMachines` and `events`, ten compound SM commands (`addStateMachine`, `addLayer`, `addState`, `addInput`, `addListener`, `addListenerAction`, `addEvent`, `addTransition`, `addCondition`, `addEventKey`), widened `moveKeyframe`/`deleteKeyframe`/`setInterpolation`, cascading deletes, and `Editor::play_*` preview session (`vbie-editor-core`, `vbie-editor-wasm`, TS bridge).
- UI: bottom panel tabs (`Timeline | State Machine`), `StateMachinePanel` + `StateGraph` (pan/zoom/fit, node drags as one `LiveEdit`, transition connect), `SmInspector` + `Conditions` (cubic curve reuse), `InputsPanel` + `EventsPanel` + Timeline `Events` row, `ListenersPanel`, and interactive Preview mode (`⇧Space`/`Esc`, live inputs, event log, active state highlighting, read-only guards).
- Built the idle/hover/pressed/success button from an empty document in the editor UI, previewed and exported `.vbie`, and verified `press` / `success done` playback in both Web Gallery and Flutter Gallery (iOS Simulator). Record: ADR-0007 (`## P3b — Editor`) and `docs/progress/2026-12-12-p3-progress.html`.

### P3c — masks ✅
- Format `1.1` non-skippable `MaskMode` (`none`/`alpha`/`luminance`), `Shape.maskMode` (`115`) and `Shape.invert` (`116`); draw list v1.1 opcodes `0x10 MASK_BEGIN`, `0x11 MASK_CONTENT`, `0x12 MASK_END` across Rust, TS and Dart (raising `minRuntime` to `1.1`, pre-P3 readers reject cleanly).
- `vbie-runtime` sibling mask grouping (`emit/mask.rs`, `factor = 1.0` + `Normal` blend on masks, degenerate mask handling) and three matching offscreen mask renderers: `vbie-raster` (`mask.rs`, premultiplied Rec.709 luminance), `@vbie/web` (`mask.ts`, pooled canvases), and `vbie_flutter` (`replay_painter.dart`, `saveLayer` + black-backed `ColorFilter.matrix` + `srcIn`/`srcOut`, verified on iOS Simulator Metal/Impeller). Shared `MAX_LAYER_DEPTH = 32` budget and malformed-stream unwinding.
- Editor: `tree()` `"mask"` field on `Shape`, `LayersPanel` context menu (`"Use as mask"` / `"Stop using as mask"`) + `M`/`L` badge, `DesignPanel` `Mask` select + conditional `Invert` checkbox (`Command::Unset` drops `minRuntime` back to `1.0`).
- Canonical `fixtures/masks.vbie.json` conformance passes all 52 images on Web and Flutter under default tolerances (zero overrides); editor walkthrough & both galleries verified; results published in `docs/progress/2026-12-14-p3-results.html`.

Still open from the P3 spec but out of P3 scope: 2D blend states, nested artboards / components, keyboard listeners. These go to P5 (§6) unless the owner pulls them in.

---

## 4. Latest completed phases: P4 and P6

- **P4c — constraints and IK ✅** (results in `docs/progress/2026-12-15-p4-results.html`):
  - Format `1.4` extends non-skippable `rig` (`600–699`) with `DistanceMode`, six constraints (`604–609`: `IKConstraint`, `TransformConstraint`, `RotationConstraint`, `ScaleConstraint`, `DistanceConstraint`, `FollowPathConstraint`), properties `609–621` (`constraintTargetId` `609`, separate from skippable `400 targetId`), and widened `302 objectId` targets (`KeyedProperty`); pre-P3 `1.0` runtimes reject with `UnsupportedVersion`.
  - `vbie-runtime` solves constraints in Kahn topological order (`Reverse(file_index)` tie-breaking + deterministic cycle fallback, `MAX_CONSTRAINTS = 256`, `MAX_IK_CHAIN = 16`) in `f64` (1-bone aim, 2-bone analytic IK, N-bone FABRIK with collinear arch init, Transform/Rotation/Scale/Distance/FollowPath) between unskinned animation and LBS skinning (`NodeView` + `emit` + `hit::node_hit`).
  - `vbie-editor-core` adds `Command::AddConstraint`, widened `Query::Rig` constraints, and `validate_set`/`validate_unset` IK chain checks; `@vbie/editor` adds `ConstraintsSection` + dashed canvas target overlay (`p4c-editor-ik.png` exported 11 objects validated as format `1.4`).
  - `fixtures/rig-ik.vbie.json` conformance passes byte-identically on Rust/Web/Flutter (`6‰` measured edge override; `p4c-gallery-web.png` & iOS Simulator Metal/Impeller `p4c-gallery-flutter.png`), and release sizes are measured (`1,324,973 B` raw / `448,892 B` gzip WASM; `1,827,088 B` `libvbie_ffi.dylib`).
- **P6 scope:** See §6 (`P6a` tool layer, `P6b` agent gateway, `P6c` chat panel with preview/Accept/Reject, `P6d` MCP server, `P6e` evaluation harness).

### P4a — text ✅
- Format `1.2` non-skippable `text` group (`500–599`): `FontAsset`, `Text`, `TextRun`, `TextAlign`/`TextWrap`/`TextOverflow`, props `500–507` (`minRuntime: 1.2`, pre-P3 `1.0` CLI rejects with `UnsupportedVersion`).
- Pure safe Rust text shaping & outline pipeline (`vbie-runtime/src/text/` via `rustybuzz = "=0.20.1"` + `ttf-parser = "=0.25.1"`), Y-down glyph emission via standard `DefinePath`/`UpdatePath`/`DrawPath`/`FreePath` opcodes, `TextCache` with `dynamic` invalidation, `[bw, bh]` clip overflow guard, `Listener` hit-testing, keyframe animation (`fontSize`, `color`, `lineHeight`, `letterSpacing`), and `set_text`/`get_text`/`text_runs`.
- Cross-runtime `setText`/`getText` API across `vbie-ffi` (`vbie_set_text`/`vbie_get_text` + keep-alive), `vbie-wasm`, `@vbie/web`, `@vbie/react` (pre-load queue), and `vbie_flutter` (NativeInstance + VbieController pre-load queue + paused-view repaint).
- `vbie-editor-core` (`AddFont`/`AddText`, `fonts`/`text` queries, `size::expand`, transforms, keyframes, summary) + `@vbie/editor` `Text (T)` tool (bundled Apache-2.0 `Roboto-Regular.ttf`) and `TextSection` inspector (multi-run edits, `.ttf`/`.otf` import, Animate ◆ key toggles).
- Canonical `fixtures/text.vbie.json` conformance passes on Rust, Web, and Flutter (with `36‰` override in `fixtures/golden-img/overrides.json`); WASM release size measured (`1,278,829 B` raw / `429,060 B` `gzip -9`), `libvbie_ffi.dylib` `1,769,168 B`. Editor walkthrough, web gallery, and iOS Simulator gallery verified visually (`docs/progress/2026-12-15-p4-progress.html`, ADR-0008 `## P4a — Text`).

### P4b — bones and skin ✅
- Format `1.3` non-skippable `rig` group (`600–699`): `Bone`, `Skin`, `SkinBone`, `VertexWeight` and properties `600–608`; older runtimes reject rigged files cleanly.
- The Rust runtime composes Bone hierarchy transforms and deforms PointsPath vertices and cubic handles with linear blend skinning (64 bones per Skin, four weights per vertex). It emits `UPDATE_PATH`; triangle/image meshes and opcode `VERTICES` remain deferred.
- `vbie-editor-core` provides `AddBone`, `BindSkin`, `SetVertexWeights` and posed `rig` query. The editor has Bone (`B`), canvas overlay, Skin bind/unbind and numeric weights with Animate ◆ for Bone length.
- Canonical `fixtures/rig-skin.vbie.json` passes Rust/Web/Flutter draw-list and image conformance (measured `7‰` edge override). A Chrome editor walkthrough exported a validated format `1.3` file with two Bone-length keys; the web gallery and iOS Simulator Metal/Impeller gallery were inspected visually (`docs/progress/2026-12-15-p4-progress.html`, ADR-0008 `## P4b — Bones & Skin`).

---

## 6. Later phases (detailed scope, so the next planner has a starting point)

### P4 — text and rig ✅

Registry ranges: text 500–599 (format `1.2`, non-skippable), rig 600–699 (format `1.3` bones/skin, format `1.4` constraints/IK, non-skippable). Text, PointsPath skinning, and constraints all resolve in Rust core and emit standard draw-list paths, documented in ADR-0008 and `docs/progress/2026-12-15-p4-results.html`.

| Part | Scope | Done when | Status |
|---|---|---|---|
| P4a Text | embedded fonts (`FontAsset`), static and runtime-settable text (`setText`/`getText`), alignment, wrapping, clip overflow, size/color/spacing animation; pure-Rust shaping in core (`rustybuzz` + `ttf-parser`); editor text tool and `TextSection`; text runs in draw lists as paths | the same text renders identically on all runtimes; designer can place and animate text; binary size impact measured and recorded (`429 KB` gz WASM, `1.77 MB` dylib) | ✅ |
| P4b Bones and skin | Bone hierarchy; PointsPath vertex and cubic-handle skinning through `UPDATE_PATH`; editor Bone tool, Skin binding and numeric weight editing. Triangle/image meshes, `VERTICES` and brush painting are deferred. | a skinned character animates identically on Rust, Web and Flutter; designer can bind and key a Bone | ✅ |
| P4c Constraints and IK | IK (1/2/N-bone FABRIK), follow path, distance, rotation, scale and transform constraints, evaluated in Kahn topological order in core before skinning; editor `ConstraintsSection` + dashed canvas target overlay | constraint fixtures byte-identical across runtimes (`rig-ik.vbie.json` green across Rust/Web/Flutter); WASM `449 KB` gz, FFI `1.83 MB` | ✅ |

Risks: a font stack in WASM and mobile binaries (size budget: spec §20 says roughly 1–3 MB per mobile architecture, 300 KB–1 MB WASM); a shaping engine choice that must be pure Rust and deterministic.

### P5 — expansion and opening up 💤 (each workstream starts only when needed)

| Workstream | Scope | Prerequisites | Done when |
|---|---|---|---|
| iOS native | Swift Package `Vbie` (xcframework + UniFFI bindings, new crate `vbie-uniffi`); `VbieView` (CADisplayLink, ProMotion), CoreGraphics replay, SwiftUI `VbiePlayer` | §11 checklist | full conformance suite passes on simulator and device |
| Android native | AAR (`libvbie.so` per ABI + Kotlin UniFFI); `VbieView` (Choreographer, Canvas); Compose `VbiePlayer`; 90/120 Hz | §11 checklist | conformance passes on emulator and device |
| React Native | JSI or uniffi-bindgen-react-native; reuse the native views, or replay on react-native-skia; same JS API as `@vbie/react` | iOS and Android native | conformance via the native views |
| Flutter Web | `vbie_flutter` on web through the WASM build behind the same Dart interface | — | Flutter web gallery plays all fixtures |
| GPU renderer | `vbie-gpu` (wgpu) replaying the same draw list to a texture; for heavy files and effects | — | goldens match; perf gain measured |
| Effects | blur, drop shadow, inner shadow, feather (registry 900–999) | GPU renderer recommended | effect fixtures across runtimes |
| Layout | flex-like responsive layout (registry 700–799) | — | responsive fixtures resize identically |
| Data binding | view models and bindings from app data to properties (registry 800–899); `viewModel` API on every runtime (spec §9) | — | bound fixture driven from each runtime API |
| State machine extras | 2D blend states, nested artboards / reusable components, keyboard listeners | P3 | fixtures and editor support |
| Figma import | direct import through the Figma API (recover native Rect/Ellipse, not just paths) | P2 SVG import exists | a Figma frame imports with editable shapes |
| Assets and publishing | asset library; publish to storage/CDN with content-hash URLs; runtime disk cache and offline fallback; `minRuntime` check before load (spec §12) | backend decision | publish → URL → plays in app |
| Collaboration | comments, share links, then real-time collaboration (a spec non-goal for the early phases) | backend, accounts | — |
| Open to external users | publish the format spec; semver + changelog + API reports (cargo-semver-checks, TS/Dart API report); packages on npm, pub.dev, Maven Central, SPM, signed and reproducible; license (MIT/Apache-2.0 for spec, core and runtimes, editor closed; legal to confirm; CLA); security process; fuzzing (`cargo-fuzz`) for parser and draw list | owner and legal decisions | first public release |

### P6 — AI agent in the editor ✅

Foundations already built: commands as plain data, `command_schema` (JSON Schema), transactions with preview, rollback and commit, `summary()`, `render_frame()` PNG, and the `keyed` command.

Tasks 1–2 provide the 17 shared Rust tools and WASM/TS bridge. Task 3 completed the HTTP/NDJSON gateway, opt-in adapters and offline planner. Task 4 added AgentPanel with canvas and timeline previews, Accept and Reject. Task 5 exposed the shared tools over MCP stdio. Task 6 passed 15/15 first drafts and 1/1 missing-selection checks on the fixed offline suite, with zero invalid documents. Task 7 verified preview, Accept, single-step Undo and Redo, Reject, and CLI validation of the browser export. [Evaluation report](progress/p6-eval/eval.md). Live provider and hosting choices remain with the owner. See `docs/progress/2026-12-15-p6-results.html`.

| Part | Scope |
|---|---|
| P6a Tool layer | shared tool definitions and executors in `vbie-editor-core::tools`. Read: `get_document_summary`, `get_selection`, `query_nodes`, `get_animation`. See: `render_frame`, `render_strip`. Edit: `create_shape`, `set_property`, `add_keyframes`, `set_interpolation`, `create_state_machine`, `add_transition`, and so on. Check: `validate`, `perf_report` |
| P6b Agent gateway | a server that calls the LLM, keeps the API key, limits permissions and logs. Provider and hosting are an **owner decision** (spec §20) |
| P6c Chat panel | in the editor: describe a request; the agent works in a draft transaction, renders frames to check itself, and shows a preview and change list; Accept turns it into one undo step, Reject drops it |
| P6d MCP server | the same tools for external agents (dev agents, Claude Code, Gemini CLI) to create fixtures and tests |
| P6e Evaluation | a prompt set and a scoring harness to measure the done criterion ("> 50% right on the first draft") |

**Done when:** a designer describes an animation in words, the agent produces a correct draft in more than 50% of cases, and the designer can refine it by hand.

---

## 7. Cross-cutting engineering work (not tied to one phase)

These gaps against the architecture spec (§14, §16, §18) should be closed before any external release. The remote exists since 2026-12-14 (`origin` on GitHub).

| Item | Why | When |
|---|---|---|
| Real-device performance pass | P0's 120 fps criterion is unverified; 10- and 50-player grids; Android high refresh; Impeller | before calling P0–P3 production-ready |
| Manual checks owed | system clipboard, File System Access pickers, macOS color panel, DPR change (BACKLOG §10) | next time a human is at the editor |
| Fuzzing (`cargo-fuzz`) for the format readers, draw-list decoder and SVG import | the spec requires it for untrusted input; reviews found hostile-input bugs in every phase | before opening up |
| Layer-dependency check in CI (cargo-deny / dependency-cruiser) | the spec asks for automated layer enforcement; today only `cargo tree` by hand and review | soon (cheap) |
| Benchmark gate (block if 10% slower than main) | the spec §16 asks for it | after the remote exists |
| semver / API reports | public API discipline (spec §18) | before opening up |
| Conformance on iOS simulator and Android emulator in CI | the spec §14 lists them | with P5 native work |
| Merge strategy | branches are stacked p0→p1→p2→p3; `main` was fast-forwarded to `feat/p3-interaction` on 2026-12-14 | **owner decision** for later phases |

## 8. Decisions owed by the owner

1. **Merging.** Decided 2026-12-14: the repo lives at `origin` (github.com/caodinhminhnhat230199/vibe_animation) and `main` = `feat/p3-interaction`. Still owed: how later phase branches merge into `main` (fast-forward or PR).
2. **After P3:** Decided 2026-12-15: execute **P4 (text and rig)** continuously followed by **P6 (AI agent)**, with local fast-forward merge into `main` allowed as each phase completes.
3. **LLM provider and where the agent gateway runs** (cost, data privacy).
4. **License** (legal confirmation; MIT/Apache-2.0 is proposed for spec, core and runtimes).
5. **The first real product consumer.** It drives which P5 workstreams start.
6. **Backend for publishing and assets** (needed by P5 assets and collaboration).

## 9. Risks to keep watching (from spec §20 plus experience so far)

| Risk | Level | Mitigation |
|---|---|---|
| Architecture drift under AI-only maintenance | High | `RULES.md`, layered AGENTS.md, independent review per task, final review per part, CI gates, ADRs |
| Very broad scope | High | phases with a real, demonstrable animation each; P5 only on demand |
| Editor UX cost (pen, timeline, graph) | High | Figma conventions; exit-path discipline; manual checks with screenshots |
| Hostile input (files, SVG, clipboard, pointer floods) | High (found every phase) | budgets with tests at and just over each limit; measured; fuzzing planned |
| Text differs across platforms | Medium | shape text in core, emit paths (P4) |
| Untested on real devices or CI | Medium | §7 items |
| Usage limits interrupt agents mid-task | Medium | the ledger and `git log` make resuming safe (RULES §5) |
| App size growth | Low | LTO, stripping; editor WASM is separate from the runtime WASM |
