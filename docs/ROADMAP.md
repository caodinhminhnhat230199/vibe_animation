# vbie roadmap

The single place that says **what vbie will become, in what order, what is done, and what "done" means for each step**. Any agent or human picking up the project starts here, after `RULES.md`.

- **Status date:** 2026-12-13. The current work branch is `feat/p3-interaction`.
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
| P3b | State machine editor | 🟡 **next** (plan ready) | the same button is built from an empty file in the editor UI and plays in both galleries | plan `2026-12-13-vbie-p3b-editor.md` |
| P3c | Masks + P3 close-out | ⬜ (design only) | alpha/luminance masks render identically on all runtimes and are editable; P3 results page | P3 spec |
| P4 | Text + rig | ⬜ | a character with bones runs identically on every runtime; text renders identically | spec §19 |
| P5 | Expansion and opening up | 💤 | per workstream (§6 below) | spec §19 |
| P6 | AI agent in the editor | ⬜ (foundations done in P2) | a designer describes an animation in words, the agent drafts it correctly in more than 50% of cases, and the designer refines it by hand | spec §8, §19 |

**Order:** P3b → P3c → then the owner chooses between **P6** (the spec allows it right after P3) and **P4**. P5 workstreams start only when a real product needs them.

---

## 3. Done phases (what exists today)

### P0 — spike ✅
- A minimal Rust core emits a draw list, replayed on React (WASM) and Flutter (FFI, iOS and Android).
- Repo skeleton, CI workflow (first run on GitHub after the 2026-12-14 push), AGENTS.md, ADR-0001.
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

---

## 4. Next: P3b — state machine editor 🟡

- **Goal:** designers build and test state machines in the editor, with no hand-written JSON.
- **Plan:** `docs/superpowers/plans/2026-12-13-vbie-p3b-editor.md`. Briefs and ledger: `.sdd/2026-12-13-vbie-p3b-editor/`; if missing, recreate them with `scripts/sdd/new-plan.sh`.

| # | Task | Done when |
|---|---|---|
| 1 | Core queries `stateMachines` (graph model, including inputs and listeners) and `events` | queries return the button's graph with exact ids and positions |
| 2 | Core commands addStateMachine / addLayer / addState / addInput / addListener (+ addListenerAction) / addEvent; cascading deletes | each command is one undo step with exact undo; deletes leave no dangling references; `validate` holds |
| 3 | addTransition / addCondition (`operator` field) / addEventKey; reuse moveKeyframe, deleteKeyframe, setInterpolation for event keys and transition curves | same, plus `animations` lists EventKeys |
| 4 | Preview play session inside editor-core (`Editor::play_*`), plus a command script that rebuilds the button | the scripted build reproduces the P3a button scenario's events |
| 5 | WASM + TS bridge | TS mirror matches the Rust JSON exactly |
| 6 | Bottom panel tabs Timeline / State Machine; graph rendering; layer tabs; select and delete | button graph renders; Entry, Any and Exit are fixed and cannot be deleted |
| 7 | Graph gestures: node drag (one LiveEdit), drag to create a transition, add-state controls, zoom and pan | every gesture exit path closes the transaction |
| 8 | Inspector: state, transition (curve via the P2c graph editor), conditions | edits are single undo steps; the Mixed rule holds |
| 9 | Inputs and Events panels; Events ◆ row on the timeline | inputs and events editable; event keys can be dragged and deleted |
| 10 | Listeners panel (target Shape/Group/Image, pointer event, actions) | listeners editable end to end |
| 11 | Preview mode (⇧Space / Esc): pointer to core, live input controls, event log, active state highlighted (`Instance::current_states`), editing disabled, tools and selection restored | the button works in Preview exactly as in the galleries |
| 12 | Walkthrough: build the button from an empty file in the UI; play it in both galleries; screenshots; ADR and AGENTS updates | P3b done criterion met |

**P3b done when:** a designer builds the idle/hover/pressed/success button from an empty file entirely in the editor UI, previews it on the canvas, exports it, and the export plays the same in the web and Flutter galleries.

## 5. P3c — masks and P3 close-out ⬜

Masks were moved from P2, because they need offscreen layers on every platform. Proposed breakdown (write the plan with the same template):

| # | Task | Notes |
|---|---|---|
| 1 | Registry: `Shape.maskMode` (none / alpha / luminance) and `invert`, in the shapes range (or effects 900–999 if no keys are free); **not skippable**, so files using masks raise `minRuntime` | ADR-0003 rules |
| 2 | Core: a masking source shape masks its following siblings in the same parent, like ClipPath scope; emission | test hostile nesting |
| 3 | Draw list v1.1 opcodes `MASK_BEGIN mode`, `MASK_CONTENT`, `MASK_END`; encoder, decoder, debug text and contract golden; ADR-0004 update | old replayers reject them, hence the minRuntime raise |
| 4 | `vbie-raster` reference: offscreen source, content, then destination-in (alpha) or luminance-to-alpha | |
| 5 | Canvas2D replay (web) | per-layer offscreen pool |
| 6 | dart:ui replay (Flutter) | saveLayer + blend modes |
| 7 | Conformance fixtures plus image goldens on three runtimes (tolerance rules from P1) | negative test: a missing mask fails |
| 8 | Editor: "Use as mask" in the layer context menu; mask mode and invert in the design panel; mask icon in the layer tree | through `edit()` |
| 9 | ADR-0007 appendix (masks), `docs/HANDOFF.md`, **P3 results page** (`docs/progress/<date>-p3-results.html`) | |

**P3c done when:** masked fixtures render identically on Rust, Web and Flutter within tolerance; a designer can create a mask in the editor; the P3 results page is published.

Still open from the P3 spec but out of P3 scope: 2D blend states, nested artboards / components, keyboard listeners. These go to P5 (§6) unless the owner pulls them in.

---

## 6. Later phases (detailed scope, so the next planner has a starting point)

### P4 — text and rig ⬜

Registry ranges: text 500–599, rig 600–699 (reserved). The spec's interim decision: the **core lays out and shapes text and emits glyphs as paths** (DEFINE_PATH). That needs no text opcode and gives identical output on every platform, at the cost of binary size (font stack). Until P4, text is converted to paths at export.

| Part | Scope | Done when |
|---|---|---|
| P4a Text | embedded fonts (subset), static and runtime-settable text, alignment, wrapping, size/color/letter-spacing animation; shaping in core (choose a pure-Rust shaper, pin exactly); editor text tool and panel; text runs in draw lists as paths | the same text renders identically on all runtimes; designer can place and animate text; binary size impact measured and recorded |
| P4b Bones and skin | Bone hierarchy, skin binding with vertex weights, mesh deform; new opcode `VERTICES` (reserved since P1) in every replayer; editor bone tool, bind and weight painting (basic) | a character with bones animates identically on all runtimes |
| P4c Constraints and IK | IK (2-bone and chain), follow path, distance, rotation, scale and transform constraints, evaluated in a fixed system order in core; editor constraint panel | constraint fixtures byte-identical across runtimes |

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

### P6 — AI agent in the editor ⬜ (can start right after P3)

Foundations already built: commands as plain data, `command_schema` (JSON Schema), transactions with preview, rollback and commit, `summary()`, `render_frame()` PNG, and the `keyed` command.

| Part | Scope |
|---|---|
| P6a Tool layer | tools generated from `command_schema` plus queries. Read: `get_document_summary`, `get_selection`, `query_nodes`, `get_animation`. See: `render_frame`, `render_strip`. Edit: `create_shape`, `set_property`, `add_keyframes`, `set_interpolation`, `create_state_machine`, `add_transition`, and so on. Check: `validate`, `perf_report` |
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
| Get CI green on GitHub | the remote exists since 2026-12-14; the first runs may show Linux image-golden drift (tiny-skia stroker uses libm) | now |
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
2. **After P3: P6 (AI agent) or P4 (text and rig) first.**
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
