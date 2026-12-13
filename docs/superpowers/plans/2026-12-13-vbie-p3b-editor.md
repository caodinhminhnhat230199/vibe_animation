# vbie P3b — State machine editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
>
> **Executor note.** Each task brief is meant to be read together with three shared sections of this file: **Global Constraints**, **Calls** and **Contracts**. Read those three, then your task; you need nothing else from this plan. Ids in tests (58, 65, 71, …) are the ids of `fixtures/button.vbie.json` (table in Contracts).

**Goal:** A designer builds the P3a button (idle / hover / pressed / success, `press` and `success` events) from an empty file in the editor UI: a State Machine graph (layers, states, transitions with conditions), panels for inputs, listeners and events, EventKeys on the timeline, and an interactive Preview on the canvas that runs the real engine. The AI agent gets the same compound commands, the same queries and the same preview session.

**Architecture:** `vbie-editor-core` gains the queries `stateMachines` and `events`, eleven compound commands (`addStateMachine`, `addLayer`, `addState`, `addTransition`, `addCondition`, `addInput`, `addListener`, `addListenerAction`, `addEvent`, `addEventKey`; deletes go through the existing cascading `delete`), widens `moveKeyframe`/`deleteKeyframe` (EventKeys) and `setInterpolation` (transitions), and a preview *session* (`Editor::play_*`) that owns a `vbie_runtime::Instance` with the state machine. `vbie-editor-wasm` and the TS `EditorCore` mirror them. The editor adds a tab strip on the Animate-mode bottom panel (Timeline | State Machine), an SVG/DOM graph, a state-machine inspector in the right column, inputs/events/listeners panels, an Events row in the timeline, and Preview mode.

**Tech Stack:** Rust (edition 2024, workspace serde/serde_json/thiserror/schemars `=1.2.3`, wasm-bindgen 0.2), TypeScript 5.9, React `19.3.1`, Vite `7.3.8`, Vitest `3.2.7`, jsdom `31.0.1`, `@testing-library/react` `16.3.3`. **No new dependency** (Rust or npm); the graph is plain SVG + DOM.

**Spec:** `docs/superpowers/specs/2026-12-12-vbie-p3-design.md`, section "Editor (P3b)" plus Goals, Anti-goals, Split (P3b) and Constraints. Builds on ADR-0006 (editor) and ADR-0007 (state machine; format names, engine step, pointer rules). P2c plan `docs/superpowers/plans/2026-12-12-vbie-p2c-animation.md` and its Calls still hold unless changed below.

## Global Constraints

- Branch `feat/p3-interaction`. Local commits only: never push, never switch branches, never commit `.superpowers/`. Stage only your task's files (other agents commit in this repo concurrently). Commit with a conventional subject, e.g. `git commit -m "feat(editor-core): …"`, plus any co-author trailer the controller gives you.
- Rust stable pinned in `rust-toolchain.toml`; Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM. Run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.
- Workspace lints: `unsafe_code = "forbid"`, clippy `unwrap_used`/`expect_used` deny (allowed in tests). Errors are `thiserror` variants of `EditError`. No panic path reachable from command/query JSON, file bytes, pointer or key input.
- Coverage: `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90` **and** `cargo llvm-cov -p vbie-editor-core --fail-under-lines 90`.
- Goldens stay byte-identical: `git status --porcelain fixtures/golden fixtures/golden-img fixtures/golden-scenario fixtures/*.vbie fixtures/*.vbie.json` is empty after every task. P3b changes no runtime crate (`vbie-runtime`, `vbie-raster`, `vbie-ffi`, `vbie-wasm`, the runtimes).
- ≤ ~400 changed lines per task, excluding `editor/src/wasm/` (generated), lockfiles, goldens and JSON command scripts. Split a file that grows past ~400 lines.
- Exact dependency versions only, published ≥ 2 weeks before 2026-12-13. This plan adds none; `git diff core/Cargo.lock pnpm-lock.yaml` must be empty.
- Layer rules (`AGENTS.md`): `vbie-editor-core` depends only on what it does today; `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm`, `vbie-cli`.
- Editor rules (`editor/AGENTS.md`), binding for every new panel:
  - React holds UI state and read-only snapshots only; panels change the document only through `editor/src/core/` (`EditorCore`), and every UI change goes through `edit(run, own?)` (`editor/src/app/edit.ts`): it pauses playback, finishes the tool, commits every other open LiveEdit, and puts an `EditorError` on the status line.
  - A live gesture (field scrub, node drag) is one `LiveEdit` (`editor/src/core/live.ts`): one undo step; Esc or a cancel rolls back; every exit path (pointer-up, blur, unmount, next press or key) commits or cancels; builders run after the rollback, so they read the start state. A drag back to the start leaves no undo step.
  - Drag gate: while a drag runs, only camera actions run and clipboard events are swallowed (capture phase); a lost pointer-up or window blur cancels it. Graph drags follow the same gate (Review Focus 1–2).
  - Editable-target guard (`editable`, `app/dom.ts`): shortcuts and key handlers ignore inputs. Native `<select>`s blur after a pick (use `Select` from `panels/PaintSection.tsx`). Typed numbers use `NumberField` (`panels/NumberField.tsx`, latches its target on focus).
  - `ui.editing` stays valid only through `watchEditing`/`pruneSelection` (`app/selection.ts`).
  - No state library, router or UI kit. Plain CSS with variables from `editor/src/app/theme.css`. Pure modules are tested with Vitest; React Testing Library only for components that hold logic.
- After any Rust change: `scripts/build-editor-wasm.sh` before `pnpm --filter @vbie/editor test | exec tsc --noEmit | lint | build`.
- The controller updates `docs/progress/2026-12-12-p3-progress.html`; implementers never edit it.

## Calls (decisions this plan makes)

1. **Queries.** One `{"query":"stateMachines"}` returns every StateMachine with its inputs, layers (states, transitions, conditions) and listeners nested; `{"query":"events"}` returns the root Events. *Deviation:* the brief lists "inputs, listeners" as queries; they are children of a machine and one snapshot per revision (as `animations`) keeps the UI consistent, so they are fields of `stateMachines` rather than separate queries.
2. **Graph positions.** States store `x`/`y` (the node centre, graph units). A coordinate a state does not store reads as its auto position: index `i` among the layer's states in file order → `x = 80 + 160·(i mod 4)`, `y = 60 + 100·⌊i/4⌋` (so the P3a button, which stores none, lays out on a grid). The query reports the resolved values; a drag writes both.
3. **Compound commands** expand to primitive `create`/`set` (P2c Call 6 style), so each is one undo step with exact undo, and `resolve`/commit validation still applies. They add semantic checks the format cannot express (a transition ends in the same layer, a condition's input is in the same machine, …) with `badCommand` messages listed in Contracts. `StateEvent` and `BlendAnimation` need no defaults or cross-checks beyond validation, so the UI creates them with primitive `create` (the agent can too).
4. **`addCondition` uses `operator`**, not `op`: `op` is the command tag. Values are `ConditionOp` names.
5. **`addListenerAction`** (not in the spec list) adds one action to an existing listener with the same validation as `addListener`'s `actions`.
6. **Widened commands, not new ones:** `moveKeyframe` and `deleteKeyframe` accept EventKey ids (the timeline's ◆ rules then work unchanged); an EventKey moves clamped to `[0, duration]` and never replaces another key (two events at one time both fire). `setInterpolation` accepts StateTransition ids (the mix curve). Other ids keep `notKeyframe` (Display unchanged).
7. **`addEventKey`** reuses an EventKey of the same event within `KEY_EPSILON` of `time` (created = `[that id]`, no change), like `setKeyframe`.
8. **Fixed states.** Entry, Any and Exit are "fixed": always present in a new layer (`addStateMachine`/`addLayer` create them at Entry (80, 60), Any (80, 160), Exit (560, 60)), never deleted from the UI, movable. `addState` refuses a second one per layer. The core's generic `delete` still removes them (the runtime treats a layer without Entry as inert).
9. **Deletes cascade through the existing `delete`** (required references delete their holder, optional ones are unset): a state takes its transitions in and out; an input takes its conditions, its actions and any BlendState1D on it; an event takes its EventKeys, StateEvents and fire actions; an animation takes the states on it; a Shape/Group/Image takes its listeners. Validation holds and one ⌘Z restores all. Accepted consequence (ADR limitation): a transition whose last condition goes becomes unconditional.
10. **Preview runs an editor-core session, not a second WASM module.** `Editor::play_start(stateMachineId)` builds `vbie_runtime::Instance::new(file, None, Some(name))` from the preview's current `File`, drawn with the preview's viewport (artboard size, `Fit::Contain` = identity), so pointer coordinates are artboard coordinates. Why: the same engine every runtime uses, one WASM module, the editor's draw-list path and zero-copy view unchanged, and the AI agent can drive interaction too. Any document change (`bump`) or `open` drops the session; `play_*` then fail with `notPlaying`. The runtime looks machines up by name, so `play_start` refuses a machine whose name another machine shares (`badCommand`, `another state machine is also named "<name>"`).
11. **Where the SM UI lives.** The State Machine panel shares the Animate-mode bottom panel with the timeline (tab strip Timeline | State Machine, `ui.tab`). The right column shows the SM inspector while `ui.graphSel` is set and the State Machine tab is shown; a press on the canvas or a layer row clears `graphSel`. Preview shows the bottom panel on the State Machine tab in either mode and restores mode/tab on exit.
12. **Preview mode.** Toolbar `Preview` (`aria-pressed`, disabled without a state machine), ⇧Space toggles (plain Space still pans), Esc leaves. Entering runs `edit(() => {})` (pauses, finishes the tool, commits LiveEdits), saves `{ tool, selection, editing, mode, tab }`, sets `editing: null`, starts the session on `ui.machine`. While previewing: `makeEdit` refuses (`Leave Preview to edit` on the status line); layers, design column, graph, listeners, events and timeline get the native `inert` attribute; the Viewport forwards pointer events to the session instead of the tool and runs only camera actions, `preview` and Esc; the inputs panel shows live controls; fired events append to `ui.log` (last 50). Exit stops the session, calls `core.invalidateDraw()` (the editor's next draw redefines every path), restores the saved fields and prunes the selection.
13. **Duplicate input names.** The runtime addresses inputs by name (first wins). The inputs panel refuses a rename to a name already used in the machine (status `An input named "<name>" already exists`); defaults (`Bool N`, `Number N`, `Trigger N`, via P2b `next_name`) are unique.
14. **`summary` is unchanged** (state machines are root objects it omits); the agent reads `stateMachines`/`events`.

## Contracts (shared by every task)

### Button fixture ids (`fixtures/button.vbie.json`, artboard "Button" 200 × 200)

Body Shape 2 (rect centre (100, 100), 140 × 56), Check Shape 6, TrimPath 13; Events 14 `press`, 15 `success` (payload `done`); Animations 16 Idle, 17 Hover, 18 Pressed, 19 Success (EventKey 56: event 15 at 0.4 s); CubicInterpolator 57 (0.25, 0.1, 0.25, 1). StateMachine 58 `Button`: BoolInput 59 `hover`, BoolInput 60 `pressed`, TriggerInput 61 `success`; layer 62 `Main`: Entry 63, Any 64, AnimationStates 65 (16), 66 (17), 67 (18, StateEvent 68 enter→14), 69 (19). Transitions (id: from→to): 70 63→65 d0; 71 65→66 d0.1 interp 57 interruptible, cond 72 `hover` equal; 73 66→65 same, cond 74 `hover` notEqual; 75 66→67 d0.05 interruptible, cond 76 `pressed`; 77 67→66 d0.1 interruptible, conds 78 `pressed` notEqual, 79 `hover`; 80 67→65 d0.1 interruptible, cond 81 `hover` notEqual; 82 64→69 d0.15, TriggerCondition 83 `success`; 84 69→65 d0.2 exitTime 1 interruptible. Listeners on 2: 85 enter (86 setTrue hover), 87 exit (88 setFalse hover, 89 setFalse pressed), 90 down (91 setTrue pressed), 92 up (93 setFalse pressed). Next free id: 94.

### Command JSON additions (`apply`; every command is one undo step, `created` as noted)

```jsonc
{ "op": "addStateMachine", "name": "Button" /*opt, default "State Machine N"*/ }                       // T2 → [sm]; + layer "Layer N" with Entry/Any/Exit (Call 8)
{ "op": "addLayer", "stateMachineId": 58, "name": "Main" /*opt, "Layer N"*/ }                         // T2 → [layer]; + Entry/Any/Exit
{ "op": "addState", "layerId": 62, "kind": "entry"|"any"|"exit"|"animation"|"blend1D", "x": 240, "y": 60,
  "animationId": 16 /*animation only, required*/, "inputId": 60 /*blend1D only, required, a NumberInput of the machine*/ }  // T2 → [state]
{ "op": "addInput", "stateMachineId": 58, "kind": "bool"|"number"|"trigger", "name": "hover" /*opt*/, "value": true | 0.5 /*opt; bool/number*/ } // T2 → [input]
{ "op": "addListener", "stateMachineId": 58, "targetId": 2, "pointerEvent": "down"|"up"|"enter"|"exit"|"move" /*opt, stored only if given*/,
  "actions": [ListenerAction…] /*opt*/ }                                                                 // T2 → [listener]
{ "op": "addListenerAction", "listenerId": 85, "action": ListenerAction }                              // T2 → [action]
{ "op": "addEvent", "name": "press" /*opt, "Event N"*/, "payload": "done" /*opt*/ }                    // T2 → [event]
{ "op": "addTransition", "fromId": 63, "toId": 65, "duration": 0 /*opt, default 0, always written*/, "exitTime": 1 /*opt*/, "interruptible": true /*opt*/ } // T3 → [transition]
{ "op": "addCondition", "transitionId": 71, "inputId": 59, "operator": "notEqual" /*opt; bool/number*/, "value": 0.5 /*opt; number, default 0 written*/ } // T3 → [condition]
{ "op": "addEventKey", "animationId": 19, "eventId": 15, "time": 0.4 }                                 // T3 → [eventKey] (Call 7)
// ListenerAction (kind follows `type`; the input must have the matching kind)
{ "type": "setBool", "inputId": 59, "change": "setTrue"|"setFalse"|"toggle" /*opt, stored only if given*/ }  // ListenerBoolChange
| { "type": "setNumber", "inputId": 60, "value": 1 }                                                    // ListenerNumberChange
| { "type": "fireTrigger", "inputId": 61 }                                                               // ListenerTriggerChange
| { "type": "fireEvent", "eventId": 14 }                                                                 // ListenerFireEvent
// Widened (T3, Call 6): moveKeyframe/deleteKeyframe take EventKey ids; setInterpolation takes StateTransition ids.
```

Only the optional fields that are given are stored (P2c rule), except `duration` (required by the format) and a NumberInput/NumberCondition/ListenerNumberChange `value` (required, default 0).

Validation messages (`badCommand` unless noted; Display is `bad command: <message>`):

| command | condition | error |
|---|---|---|
| addLayer, addInput, addListener | `stateMachineId` not a StateMachine | `notStateMachine` (new) |
| addState | `layerId` not a StateMachineLayer | `object {id} is not a state machine layer` |
| addState | non-finite x/y | `nonFinite` (key `x` / `y`) |
| addState | `animationId` missing on animation, or given on another kind; same for `inputId`/blend1D | `{field} is required for {kind} states` / `{field} does not apply to {kind} states` (field `animationId`/`inputId`, kind as in JSON) |
| addState | `animationId` not an Animation | `notAnimation` |
| addState | blend input not a NumberInput of the layer's machine | `input {id} is not a number input of this state machine` |
| addState | second entry/any/exit in a layer | `the layer already has an {kind} state` |
| addInput | value of the wrong JSON kind (bool for bool, number for number) | `wrongKind` (key `value`) |
| addInput | value on a trigger | `a trigger input takes no value` |
| addListener | target not a Shape/Group/Image under the first artboard | `object {id} is not a Shape, Group or Image of the first artboard` |
| addListener, addListenerAction | input of the wrong kind or another machine | `input {id} is not a {bool|number|trigger} input of this state machine` |
| addListener, addListenerAction | `eventId` not an Event | `object {id} is not an event` |
| addListenerAction | `listenerId` not a Listener | `object {id} is not a listener` |
| addTransition | `fromId` not Entry/Any/Animation/Blend state | `object {id} cannot start a transition` |
| addTransition | `toId` not an Animation/Blend/Exit state of the same layer | `a transition must end at an animation, blend or exit state of the same layer` |
| addTransition | negative duration / exitTime | `duration must not be negative` / `exitTime must not be negative` (non-finite → `nonFinite`) |
| addCondition | `transitionId` not a StateTransition | `object {id} is not a transition` |
| addCondition | input not in the transition's machine | `input {id} is not an input of this state machine` |
| addCondition | operator or value on a trigger; value on a bool | `a trigger condition takes no operator or value` / `a bool condition takes no value` |
| addEventKey | not an Animation / not an Event / time outside | `notAnimation` / `object {id} is not an event` / `keyframe time is outside the animation` |

Enum names (`change`, `operator`, `pointerEvent`) are checked by the normal `create` validation (`wrongKind`).

### Query JSON additions (T1; T3 adds `events` to AnimationInfo)

```jsonc
// {"query":"stateMachines"} → StateMachineInfo[] in file order (button excerpt)
{ "id": 58, "name": "Button",
  "inputs": [ { "id": 59, "type": "bool", "name": "hover", "value": false },
              { "id": 60, "type": "bool", "name": "pressed", "value": false },
              { "id": 61, "type": "trigger", "name": "success" } ],          // number: { "type": "number", "value": 0.5 }
  "layers": [ { "id": 62, "name": "Main",
    "states": [ { "id": 63, "kind": "entry", "x": 80, "y": 60 },
                { "id": 64, "kind": "any", "x": 240, "y": 60 },
                { "id": 65, "kind": "animation", "x": 400, "y": 60, "animationId": 16, "speed": 1, "events": [] },
                { "id": 67, "kind": "animation", "x": 80, "y": 160, "animationId": 18, "speed": 1,
                  "events": [ { "id": 68, "eventId": 14, "when": "enter" } ] }, … ],
                // blend1D: { "kind": "blend1D", "x", "y", "inputId": 60, "blend": [ { "id", "animationId", "value" } ] (file order), "events": [] }
    "transitions": [   // file order across the layer's states
      { "id": 71, "from": 65, "to": 66, "duration": 0.1, "exitTime": 0, "interruptible": true,
        "interpolation": { "type": "cubic", "x1": 0.25, "y1": 0.1, "x2": 0.25, "y2": 1 },
        "conditions": [ { "id": 72, "type": "bool", "inputId": 59, "op": "equal" } ] },
      { "id": 82, "from": 64, "to": 69, "duration": 0.15, "exitTime": 0, "interruptible": false,
        "interpolation": { "type": "linear" }, "conditions": [ { "id": 83, "type": "trigger", "inputId": 61 } ] }, … ] } ],
        // number condition: { "type": "number", "inputId", "op", "value" }
  "listeners": [ { "id": 87, "targetId": 2, "pointerEvent": "exit", "actions": [
      { "id": 88, "type": "setBool", "inputId": 59, "change": "setFalse" },
      { "id": 89, "type": "setBool", "inputId": 60, "change": "setFalse" } ] }, … ] }
      // { "type": "setNumber", "inputId", "value" } | { "type": "fireTrigger", "inputId" } | { "type": "fireEvent", "eventId" }
// {"query":"events"} → [ { "id": 14, "name": "press", "payload": "" }, { "id": 15, "name": "success", "payload": "done" } ]
// AnimationInfo (T3) gains "events": [ { "id": 56, "eventId": 15, "time": 0.4 } ]  (sorted by time, ties in file order)
```

Defaults fill unstored values (`op` equal, `change` setTrue, `pointerEvent` down, `speed` 1, `exitTime` 0, `interruptible` false, `when` enter, input `value` false/0). Floats go through `value_json` (as `animations`), so f32s read as written.

### Errors (new `EditError` variants)

| variant | `code()` | Display |
|---|---|---|
| `NotStateMachine(u32)` (T2) | `notStateMachine` | `object {0} is not a state machine` |
| `NotPlaying` (T4) | `notPlaying` | `no preview is running` |

T4's `play_start` reuses `NotStateMachine` for an id that is no StateMachine or that the runtime does not find on the first artboard, and maps a runtime budget error (`RuntimeError::NotSupported(msg)`) to `badCommand` with `msg`.

### Rust API additions (`core/crates/vbie-editor-core`)

```rust
// command.rs — Command gains (all derive JsonSchema; field renames as in the JSON above)
AddStateMachine { #[serde(default)] name: Option<String> },
AddLayer { #[serde(rename = "stateMachineId")] state_machine_id: u32, #[serde(default)] name: Option<String> },
AddState { #[serde(rename = "layerId")] layer_id: u32, kind: StateKind, x: f32, y: f32,
           #[serde(rename = "animationId", default)] animation_id: Option<u32>, #[serde(rename = "inputId", default)] input_id: Option<u32> },
AddInput { #[serde(rename = "stateMachineId")] state_machine_id: u32, kind: InputKind, #[serde(default)] name: Option<String>, #[serde(default)] value: Option<serde_json::Value> },
AddListener { #[serde(rename = "stateMachineId")] state_machine_id: u32, #[serde(rename = "targetId")] target_id: u32,
              #[serde(rename = "pointerEvent", default)] pointer_event: Option<String>, #[serde(default)] actions: Vec<ListenerAction> },
AddListenerAction { #[serde(rename = "listenerId")] listener_id: u32, action: ListenerAction },
AddEvent { #[serde(default)] name: Option<String>, #[serde(default)] payload: Option<String> },
AddTransition { #[serde(rename = "fromId")] from_id: u32, #[serde(rename = "toId")] to_id: u32, #[serde(default)] duration: Option<f32>,
                #[serde(rename = "exitTime", default)] exit_time: Option<f32>, #[serde(default)] interruptible: Option<bool> },
AddCondition { #[serde(rename = "transitionId")] transition_id: u32, #[serde(rename = "inputId")] input_id: u32,
               #[serde(default)] operator: Option<String>, #[serde(default)] value: Option<f32> },
AddEventKey { #[serde(rename = "animationId")] animation_id: u32, #[serde(rename = "eventId")] event_id: u32, time: f32 },
#[serde(rename_all = "camelCase")] pub enum StateKind { Entry, Any, Exit, Animation, #[serde(rename = "blend1D")] Blend1D }
#[serde(rename_all = "camelCase")] pub enum InputKind { Bool, Number, Trigger }
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ListenerAction { SetBool { #[serde(rename = "inputId")] input_id: u32, #[serde(default)] change: Option<String> },
    SetNumber { #[serde(rename = "inputId")] input_id: u32, value: f32 }, FireTrigger { #[serde(rename = "inputId")] input_id: u32 },
    FireEvent { #[serde(rename = "eventId")] event_id: u32 } }
// lib.rs re-exports StateKind, InputKind, ListenerAction. query.rs: Query gains StateMachines, Events.

// sm_query.rs (T1)
pub(crate) fn state_machines(doc: &EditDocument) -> serde_json::Value;
pub(crate) fn events(doc: &EditDocument) -> serde_json::Value;
// sm_edit.rs (T2): one fn per command returning compound::Expansion, plus
pub(crate) fn machine_of(doc: &EditDocument, id: u32) -> Option<u32>;   // the StateMachine at or above `id`
// sm_link.rs (T3): add_transition, add_condition, add_event_key
// play.rs (T4)
pub(crate) struct Play { instance: vbie_runtime::Instance, view: vbie_runtime::Viewport }
impl Editor {
    pub fn play_start(&mut self, state_machine: u32) -> Result<(), EditError>;
    pub fn play_stop(&mut self);
    pub fn playing(&self) -> bool;
    pub fn play_advance(&mut self, dt: f32) -> Result<bool, EditError>;                 // true iff the pose changed
    pub fn play_pointer(&mut self, kind: u32, x: f32, y: f32) -> Result<bool, EditError>; // kind: PointerKind (0 down,1 up,2 move,3 leave); other → badCommand "unknown pointer kind {kind}"
    pub fn play_set_bool(&mut self, name: &str, value: bool) -> Result<bool, EditError>;
    pub fn play_set_number(&mut self, name: &str, value: f32) -> Result<bool, EditError>;
    pub fn play_fire_trigger(&mut self, name: &str) -> Result<bool, EditError>;
    pub fn play_inputs(&self) -> Result<String, EditError>;     // vbie_runtime::inputs_json
    pub fn play_events(&mut self) -> Result<String, EditError>; // drains; vbie_runtime::events_json
    pub fn play_draw(&mut self) -> Result<usize, EditError>;    // into the editor's encoder; `draw_list()` returns it
}
```

### WASM API (T5, `vbie-editor-wasm`, each backed by a private `*_json` helper like the existing ones)

`play_start(id: u32) -> Result<(), JsError>`, `play_stop()`, `playing() -> bool`, `play_advance(dt: f32) -> Result<bool, JsError>`, `play_pointer(kind: u32, x: f32, y: f32) -> Result<bool, JsError>`, `play_set_bool(name: &str, v: bool) -> Result<bool, JsError>`, `play_set_number(name: &str, v: f32) -> Result<bool, JsError>`, `play_fire_trigger(name: &str) -> Result<bool, JsError>`, `play_inputs() -> Result<String, JsError>`, `play_events() -> Result<String, JsError>`, `play_draw() -> Result<usize, JsError>`. New commands and queries go through `apply`/`query`.

### TS API (`editor/src/core/`, T5)

```ts
// types.ts
export type StateKind = 'entry' | 'any' | 'exit' | 'animation' | 'blend1D';
export type InputType = 'bool' | 'number' | 'trigger';
export type ConditionOp = 'equal' | 'notEqual' | 'less' | 'lessOrEqual' | 'greater' | 'greaterOrEqual';
export type ListenerEvent = 'down' | 'up' | 'enter' | 'exit' | 'move';
export type BoolChange = 'setFalse' | 'setTrue' | 'toggle';
export type InputInfo = { id: number; type: 'bool'; name: string; value: boolean } | { id: number; type: 'number'; name: string; value: number } | { id: number; type: 'trigger'; name: string };
export interface StateEventInfo { id: number; eventId: number; when: 'enter' | 'exit' }
export interface BlendInfo { id: number; animationId: number; value: number }
export interface StateInfo { id: number; kind: StateKind; x: number; y: number; animationId?: number; speed?: number; inputId?: number; blend?: BlendInfo[]; events?: StateEventInfo[] }
export type ConditionInfo = { id: number; type: 'bool'; inputId: number; op: ConditionOp } | { id: number; type: 'number'; inputId: number; op: ConditionOp; value: number } | { id: number; type: 'trigger'; inputId: number };
export interface TransitionInfo { id: number; from: number; to: number; duration: number; exitTime: number; interruptible: boolean; interpolation: Interpolation; conditions: ConditionInfo[] }
export interface LayerInfo { id: number; name: string; states: StateInfo[]; transitions: TransitionInfo[] }
export type ListenerAction = { type: 'setBool'; inputId: number; change?: BoolChange } | { type: 'setNumber'; inputId: number; value: number } | { type: 'fireTrigger'; inputId: number } | { type: 'fireEvent'; eventId: number };
export type ListenerActionInfo = ListenerAction & { id: number };
export interface ListenerInfo { id: number; targetId: number; pointerEvent: ListenerEvent; actions: ListenerActionInfo[] }
export interface StateMachineInfo { id: number; name: string; inputs: InputInfo[]; layers: LayerInfo[]; listeners: ListenerInfo[] }
export interface EventInfo { id: number; name: string; payload: string }
export interface EventKeyInfo { id: number; eventId: number; time: number }
// AnimationInfo gains: events: EventKeyInfo[]
export interface LiveInput { name: string; type: InputType; value?: boolean | number }
export interface PlayEvent { name: string; payload: string }
export const POINTER = { down: 0, up: 1, move: 2, leave: 3 } as const;
export type PointerKind = (typeof POINTER)[keyof typeof POINTER];
// Command gains the ten ops above (fields as in the JSON); ErrorCode gains 'notStateMachine' | 'notPlaying'.

// editor-core.ts — EditorCore gains
stateMachines(): StateMachineInfo[]; events(): EventInfo[];
get playing(): boolean;
playStart(machine: number): void;      // throws EditorError; then notifies (bump)
playStop(): void;                       // no-op when not playing; notifies
playAdvance(dt: number): boolean;       // notifies only when it returns true
playPointer(kind: PointerKind, x: number, y: number): boolean;
playSetBool(name: string, v: boolean): boolean; playSetNumber(name: string, v: number): boolean; playFireTrigger(name: string): boolean; // each notifies
playInputs(): LiveInput[]; playEvents(): PlayEvent[];   // playEvents drains
drawList(): Uint8Array;                 // while playing: the session's list (play_draw), else as today
// open() (replace) clears `playing`. A play* call failing with notPlaying sets playing false before rethrowing.
```

### TS UI contracts (final shape; the owning task adds each piece)

```ts
// store/ui.ts
export type BottomTab = 'timeline' | 'stateMachine';                 // T6
export type GraphSel = { kind: 'state' | 'transition'; id: number } | null;
// UiState gains: tab: BottomTab ('timeline'); machine: number | null; layer: number | null; graphSel: GraphSel (all null)  — T6
//                preview: boolean (false); log: PlayEvent[] ([])                                                          — T11
// app/machine.ts (T6)
export function pruneMachine(ui: Store<UiState>, machines: StateMachineInfo[]): void;
//   machine missing → first machine id or null; layer not in the machine → its first layer or null;
//   graphSel not among the layer's states/transitions → null. Sets only changed fields, in one ui.set.
// panels/sm-graph.ts (T6, T7)
export const NODE_W = 120; export const NODE_H = 36;
export interface GraphNode { id: number; kind: StateKind; x: number; y: number; label: string; fixed: boolean }
export interface GraphEdge { id: number; from: number; to: number; path: string; mid: Pt2; label: string }
export function graphNodes(layer: LayerInfo, anims: AnimationInfo[], inputs: InputInfo[]): GraphNode[];
export function border(n: GraphNode, toward: Pt2): Pt2;
export function edgePath(a: GraphNode, b: GraphNode, offset: number): { path: string; mid: Pt2 };
export function graphEdges(layer: LayerInfo, nodes: GraphNode[]): GraphEdge[];
export function nodeAt(nodes: GraphNode[], p: Pt2): GraphNode | null;            // T7
export function fitView(nodes: GraphNode[], w: number, h: number): Camera;       // T7; zoomToRect(union, w, h, 24)
// panels/timeline-model.ts (T9): Row gains `kind?: 'event'`
export function eventRow(anim: AnimationInfo, events: EventInfo[]): Row | null;  // null when events is empty
// app/preview.ts (T11)
export function pointerKinds(e: { type: string; button: number; isPrimary: boolean; pointerType: string }): PointerKind[];
export function appendLog(log: PlayEvent[], events: PlayEvent[]): PlayEvent[];   // keeps the last 50
export function stepPreview(core: Pick<EditorCore, 'playAdvance' | 'playEvents'>, ui: Store<UiState>, dt: number): void;
export function startPreview(core: EditorCore, ui: Store<UiState>): () => void;  // rAF loop of stepPreview, dt clamped to [0, 0.25] s
// app/shortcuts.ts (T11): Action gains 'preview' (⇧Space); export const allowedInPreview = (a: Action) => CAMERA.has(a) || a === 'preview';
```

Labels: Entry `Entry`, Any `Any State`, Exit `Exit`, AnimationState = its animation's name (`?` if missing), BlendState1D `Blend <input name>`. Edge label `<from label> → <to label>`. Colors: accent `#0d99ff`; fixed nodes use `--text-dim` borders; the selected node/edge uses the accent.

## Review Focus

1. **Node drag in the graph** must obey the LiveEdit and drag-gate rules exactly like a key drag: one `LiveEdit` through `edit(…, live)`, previews from the start position, pointer-up commits one step, a drag back to the start leaves no step, Esc / pointer-cancel / lost capture / window blur / a second pointer / unmount roll back, and while it runs every key but Esc and every clipboard event is stopped in the capture phase (⌘Z or ⌫ mid-drag must not undo or delete the dragged state). Covered by T7 `node_drag_is_one_live_edit` and `graph_drag_gate`.
2. **Transition rubber band and graph pan** are UI-only gestures (no LiveEdit, no transaction) under the same gate; a drop applies one `addTransition` through `edit()`; a drop on Entry, Any, empty space, Esc or a cancel applies nothing. Covered by T7 `connect_creates_one_transition`.
3. **Deleting something a state machine references** (an animation tab ×, an input, an event, the listener's target shape) must leave a valid document, prune `ui.graphSel`/the inspector without a stale id, and restore everything with one ⌘Z. Covered by T2 `deletes_cascade_cleanly` and T8 `deleting_an_animation_prunes_the_graph`.
4. **Preview is read-only.** No path may edit the document while previewing (panels, ⌫, ⌘Z, paste, tools, rename fields), and leaving restores tool, selection, editing, mode and tab with the document revision unchanged. Covered by T11 `preview_blocks_edits_and_restores`.
5. **⌫ in the graph** deletes the selected state or transition only while the graph has focus, never canvas nodes, never Entry/Any/Exit; the key never reaches the canvas. Covered by T6 `select_and_delete_stay_in_the_graph`.

---

## File Structure

```
core/crates/vbie-editor-core/src/{sm_query.rs, query.rs, lib.rs}, tests/state_machine.rs                                   # T1
core/crates/vbie-editor-core/src/{sm_edit.rs, command.rs, compound.rs, error.rs, lib.rs}, tests/{state_machine.rs, ai.rs}    # T2
core/crates/vbie-editor-core/src/{sm_link.rs, keyframe.rs, keyframe_edit.rs, animations.rs, command.rs, compound.rs}, tests/{state_machine.rs, animation.rs, ai.rs}  # T3
core/crates/vbie-editor-core/src/{play.rs, editor.rs, error.rs, lib.rs}, tests/{play.rs, button-sm.commands.json}           # T4
core/crates/vbie-editor-wasm/src/lib.rs, editor/src/core/{types.ts, editor-core.ts}, editor/test/{editor-core.test.ts, + AnimationInfo fakes}  # T5
editor/src/{store/ui.ts, app/machine.ts, app/App.tsx, app/theme.css, panels/{sm-graph.ts, BottomPanel.tsx, StateMachinePanel.tsx, StateGraph.tsx, Timeline.tsx}}, editor/test/{machine.test.ts, sm-graph.test.ts, state-machine-panel.test.tsx}  # T6
editor/src/panels/{sm-graph.ts, StateGraph.tsx}, editor/test/{sm-graph.test.ts, state-graph.test.tsx}                      # T7
editor/src/{panels/SmInspector.tsx, panels/Conditions.tsx, panels/GraphEditor.tsx, app/App.tsx}, editor/test/{sm-inspector.test.tsx, app.test.tsx}  # T8
editor/src/panels/{InputsPanel.tsx, EventsPanel.tsx, StateMachinePanel.tsx, timeline-model.ts, TimelineRows.tsx}, editor/test/{inputs-events.test.tsx, timeline-model.test.ts, timeline-rows.test.tsx}  # T9
editor/src/panels/{ListenersPanel.tsx, StateMachinePanel.tsx}, editor/test/listeners.test.tsx                               # T10
editor/src/{app/preview.ts, app/shortcuts.ts, app/edit.ts, app/Toolbar.tsx, app/App.tsx, viewport/Viewport.tsx, panels/InputsPanel.tsx, store/ui.ts}, editor/test/{preview.test.ts, shortcuts.test.ts, edit.test.ts, toolbar.test.tsx, viewport.test.tsx, app.test.tsx}  # T11
docs/adr/0007-state-machine.md, editor/AGENTS.md, AGENTS.md, core/AGENTS.md, docs/progress/img/p3b-*.png                    # T12
```

---

### Task 1: `stateMachines` and `events` queries

**Files:**
- Create: `core/crates/vbie-editor-core/src/sm_query.rs`, `core/crates/vbie-editor-core/tests/state_machine.rs`
- Modify: `core/crates/vbie-editor-core/src/{query.rs, lib.rs}`

**Interfaces:**
- Consumes: `query::value_json`, `keyframe::interpolation_of` (it reads `interp` of any object, so it serves transitions), `doc::float_or_default`, the children-map pattern of `animations.rs`.
- Produces: `Query::{StateMachines, Events}`, `sm_query::{state_machines, events}` (Contracts "Query JSON"; Call 2 positions).
- Kind names: EntryState `entry`, AnyState `any`, ExitState `exit`, AnimationState `animation`, BlendState1D `blend1D`; inputs and conditions `bool`/`number`/`trigger`; actions `setBool`/`setNumber`/`fireTrigger`/`fireEvent`. Objects of other types under a machine or layer are skipped. Transitions are listed per layer in file order of the transitions themselves; `from` is the parent state.

- [ ] **Step 1: Write failing tests** (`tests/state_machine.rs`; open `fixtures/button.vbie.json` with `Editor::open`; JSON compared as `serde_json::Value`, floats within 1e-6)
  - `state_machines_query_reports_the_button`: one machine, id 58, name `Button`.
    - `inputs` equals exactly the Contracts array.
    - Layer 62 `Main`; its states' `(id, kind, x, y)` are `(63, entry, 80, 60)`, `(64, any, 240, 60)`, `(65, animation, 400, 60)`, `(66, animation, 560, 60)`, `(67, animation, 80, 160)`, `(69, animation, 240, 160)`; state 65 has `animationId 16, speed 1, events []`; state 67 `events == [{"id":68,"eventId":14,"when":"enter"}]`.
    - Transition ids in order `[70, 71, 73, 75, 77, 80, 82, 84]`; 71 and 82 equal the Contracts objects; 84 is `{from 69, to 65, duration 0.2, exitTime 1, interruptible true, interpolation linear, conditions []}`; 77's conditions are `[{"id":78,"type":"bool","inputId":60,"op":"notEqual"}, {"id":79,"type":"bool","inputId":59,"op":"equal"}]`.
    - `listeners` ids `[85, 87, 90, 92]`; 87 equals the Contracts object; 85 `pointerEvent "enter"`.
  - `positions_prefer_stored_values`: on the button, `apply [set 65 x 10, set 66 y 20]` → state 65 is `(10, 60)` and 66 is `(560, 20)`.
  - `number_and_blend_shapes`: on the button, `create NumberInput {parentId 58, name "level", value 0.5}` (→ 94), `create BlendState1D {parentId 62, inputId 94, x 5, y 6}` with child `BlendAnimation {animationId 16, value 0}` (→ 95, 96), `create StateTransition {parentId 65, targetId 95, duration 0}` with child `NumberCondition {inputId 94, op "greater", value 0.25}` (→ 97, 98), `create Listener {parentId 58, targetId 6}` with children `ListenerNumberChange {inputId 94, value 1}`, `ListenerTriggerChange {inputId 61}`, `ListenerFireEvent {eventId 14}`. Then: input 94 is `{"id":94,"type":"number","name":"level","value":0.5}`; state 95 is `{"id":95,"kind":"blend1D","x":5,"y":6,"inputId":94,"blend":[{"id":96,"animationId":16,"value":0}],"events":[]}`; condition 98 `{"id":98,"type":"number","inputId":94,"op":"greater","value":0.25}`; the new listener has `pointerEvent "down"` and actions `[{setNumber 94 value 1}, {fireTrigger 61}, {fireEvent 14}]` with their ids.
  - `events_query`: button → exactly `[{"id":14,"name":"press","payload":""},{"id":15,"name":"success","payload":"done"}]`; `Editor::new()` → `[]`, and `stateMachines` → `[]`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test state_machine` → FAIL (unknown query).
- [ ] **Step 3: Implement** `sm_query.rs` per the Interfaces and wire both variants in `query::run`.
- [ ] **Step 4: Verify** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, both coverage commands → PASS; goldens clean.
- [ ] **Step 5: Commit** `feat(editor-core): query state machines and events`.

---

### Task 2: Structure commands — machines, layers, states, inputs, listeners, events

**Files:**
- Create: `core/crates/vbie-editor-core/src/sm_edit.rs`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, compound.rs, error.rs, lib.rs}`, `core/crates/vbie-editor-core/tests/{state_machine.rs, ai.rs}`

**Interfaces:**
- Consumes: `compound::{Expansion, next_name}`, `keyframe::{create, finite, animation}`, `resolve::existing`, `query::first_artboard`, the nested-create `flatten` (build a `NewObject` tree and return `compound::flatten`'s expansion; make it `pub(crate)` if needed), `sm_query::state_machines` (T1) in tests.
- Produces: `Command::{AddStateMachine, AddLayer, AddState, AddInput, AddListener, AddListenerAction, AddEvent}`, `StateKind`, `InputKind`, `ListenerAction`, `EditError::NotStateMachine`, `sm_edit::machine_of` (Contracts). Dispatch them in `compound::expand`.
- Defaults: names via `next_name(doc, "State Machine" | "Layer" | "Bool" | "Number" | "Trigger" | "Event")`. A new layer (also the one `addStateMachine` makes) holds, in this order, `EntryState {x 80, y 60}`, `AnyState {x 80, y 160}`, `ExitState {x 560, y 60}` (Call 8). `addStateMachine` returns `[sm]` only.
- `addInput`: bool `value` → `boolValue`; number `value` → `value` (default 0, always written).
- `addListener` creates the Listener with its actions as nested children (validated first, Contracts table).

- [ ] **Step 1: Write failing tests** (`tests/state_machine.rs`; every success is exactly one undo step and `undo()` restores the previous `write_json` byte for byte; the commit validates)
  - `add_state_machine_makes_a_ready_layer`: `Editor::new()` + `addStateMachine` → `[2]`; `stateMachines` = `[{id 2, name "State Machine 1", inputs [], layers [{id 3, name "Layer 1", states [(4 entry 80 60), (5 any 80 160), (6 exit 560 60)], transitions []}], listeners []}]`. `addStateMachine name "Button"` → named `Button`. `addLayer stateMachineId 2` → `[n]` named `Layer 2` with its own Entry/Any/Exit. `addLayer stateMachineId 1` → `notStateMachine`, Display `object 1 is not a state machine`.
  - `add_state_kinds`: button + `addAnimation duration 1` (→ 94); `addState layerId 62 kind "animation" x 1 y 2 animationId 94` → `[95]`, reported `{95, animation, 1, 2, animationId 94, speed 1, events []}`. Errors: `kind "animation"` without `animationId` → Display `bad command: animationId is required for animation states`; `kind "exit" animationId 16` → `bad command: animationId does not apply to exit states`; `kind "entry"` → `bad command: the layer already has an entry state`; `kind "exit"` succeeds once (the button layer has none) and fails the second time; `layerId 58` → `bad command: object 58 is not a state machine layer`; `animationId 2` → `notAnimation`; `x` 1e39 → `nonFinite`. Blend: `addInput 58 kind "number"` (→ n) then `addState kind "blend1D" inputId n` → ok; `inputId 59` → `bad command: input 59 is not a number input of this state machine`.
  - `add_inputs_and_events`: button `addInput 58 kind "bool"` → name `Bool 1`, value false; `kind "number" value 2.5` → `{type number, value 2.5}`; `kind "trigger" value 1` → `bad command: a trigger input takes no value`; `kind "bool" value 3` → `wrongKind`. `addEvent` → name `Event 1`, payload ""; `addEvent name "tap" payload "x"` reported as such by `events`.
  - `add_listener_and_actions`: button `addListener 58 targetId 6 pointerEvent "up" actions [{type setBool inputId 60 change "toggle"}, {type fireEvent eventId 15}]` → `[94]`; the listener reads `{94, targetId 6, pointerEvent "up", actions [{95 setBool 60 toggle}, {96 fireEvent 15}]}`. `addListenerAction listenerId 94 action {type setNumber inputId 59 value 1}` → `bad command: input 59 is not a number input of this state machine`; `{type fireTrigger inputId 61}` → `[97]`. `targetId 13` (a TrimPath) → `bad command: object 13 is not a Shape, Group or Image of the first artboard`; `listenerId 58` → `bad command: object 58 is not a listener`; `{type fireEvent eventId 2}` → `bad command: object 2 is not an event`; `pointerEvent "hover"` → `wrongKind`.
  - `deletes_cascade_cleanly` (Review Focus 3), each on a fresh button, each one undo step that restores the file exactly, and after each `vbie_format::validate` passes and no remaining object references a missing id:
    - `delete 66` (Hover) → transitions 71 and 77 (into 66), 73 and 75 (out of 66) and their conditions 72, 74, 76, 78, 79 are gone; 70, 80, 82, 84 remain.
    - `delete 59` (hover) → conditions 72, 74, 79, 81 and actions 86, 88 gone; transition 71 remains with `conditions []`.
    - `delete 14` (press) → StateEvent 68 gone; `delete 15` → EventKey 56 gone.
    - `delete 16` (Idle) → state 65 and transitions 70, 71, 73, 80, 84 gone.
    - `delete 2` (Body) → listeners 85, 87, 90, 92 and their actions gone.
    - `delete 62` → the layer, its states and transitions gone; `delete 58` → every object with id 58..=93 gone.
  - `keyed_passes_machine_commands_through`: bounce (`fixtures/bounce.vbie.json`), `keyed animationId 6 time 0.5 [addStateMachine]` → `[14]`, no KeyedProperty added; then `keyed 6 time 0.5 [set <entry id> x 300]` stores `x 300` on the state (states are not animatable).
  - `tests/ai.rs` `command_schema_covers_every_command`: add `addStateMachine, addLayer, addState, addInput, addListener, addListenerAction, addEvent` to the expected op set.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test state_machine --test ai` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and the Contracts table. `machine_of` walks `doc.ancestors` (inclusive) to the StateMachine.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS; goldens clean.
- [ ] **Step 5: Commit** `feat(editor-core): add state machines, layers, states, inputs, listeners and events`.

---

### Task 3: Transitions, conditions, event keys and widened keyframe commands

**Files:**
- Create: `core/crates/vbie-editor-core/src/sm_link.rs`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, compound.rs, keyframe.rs, keyframe_edit.rs, animations.rs}`, `core/crates/vbie-editor-core/tests/{state_machine.rs, animation.rs, ai.rs}`

**Interfaces:**
- Consumes: `sm_edit::machine_of` (T2), `keyframe::{animation, check_time, same_time, create, finite}`, the `deleteKeyframe`/`moveKeyframe`/`setInterpolation` expansions.
- Produces: `Command::{AddTransition, AddCondition, AddEventKey}`, `sm_link::{add_transition, add_condition, add_event_key}`; the Call 6 widening; `AnimationInfo.events` (Contracts).
- `addTransition` creates `StateTransition {targetId: toId, duration}` (+ given `exitTime`, `interruptible`) as the last child of `fromId`. Self-transitions are allowed (the runtime plays them).
- `addCondition` picks the type from the input: BoolInput → BoolCondition (`op` if given), NumberInput → NumberCondition (`op` if given, `value` always, default 0), TriggerInput → TriggerCondition.
- `moveKeyframe`: an EventKey's duration is its parent Animation's; EventKeys never delete or get deleted by a move. `deleteKeyframe`: an EventKey is a plain `delete`. `setInterpolation` on a StateTransition behaves as on a keyframe (new interpolator per id, old one deleted when unused).

- [ ] **Step 1: Write failing tests** (one undo step each, exact undo, commit validates)
  - `add_transition_rules` (button): `addTransition fromId 65 toId 67` → `[94]`, reported `{94, from 65, to 67, duration 0, exitTime 0, interruptible false, interpolation linear, conditions []}`; with `duration 0.3 exitTime 0.5 interruptible true` the fields read back. `fromId 65 toId 65` → ok (self). Errors: `fromId 59` → `bad command: object 59 cannot start a transition`; `toId 63` (Entry) and `toId 64` (Any) → `bad command: a transition must end at an animation, blend or exit state of the same layer`; a state of another layer (after `addLayer 58`, its exit) → same message; `duration -1` → `bad command: duration must not be negative`; `exitTime -0.5` → `bad command: exitTime must not be negative`; `duration` NaN can't be JSON, so `1e39` → `nonFinite`.
  - `add_condition_by_input_kind` (button): `addCondition transitionId 70 inputId 59` → `{bool, op equal}`; `operator "notEqual"` → `op notEqual`; trigger 61 → `{trigger}`; after `addInput 58 kind "number"` (→ n), `inputId n operator "greaterOrEqual" value 2` → `{number, op greaterOrEqual, value 2}` and without value → `value 0`. Errors: `transitionId 65` → `bad command: object 65 is not a transition`; trigger with `operator "equal"` → `bad command: a trigger condition takes no operator or value`; bool with `value 1` → `bad command: a bool condition takes no value`; an input of a second machine (`addStateMachine` + `addInput`) → `bad command: input <id> is not an input of this state machine`; `operator "is"` → `wrongKind`.
  - `event_keys` (button): `addEventKey animationId 19 eventId 14 time 0.2` → `[94]`; `animations` lists for 19 `events [{94, eventId 14, time 0.2}, {56, eventId 15, time 0.4}]`; the same call with `time 0.20005` → `[94]`, no record (undo count unchanged). `time 0.6` → `bad command: keyframe time is outside the animation`; `eventId 2` → `bad command: object 2 is not an event`; `animationId 62` → `notAnimation`.
  - `widened_keyframe_commands` (button): `moveKeyframe [56] delta 0.5` → time 0.5 (duration 0.5, clamped); `moveKeyframe [56, 53] delta -1` → both 0 (53 is a Keyframe of animation 19); `deleteKeyframe [56]` → gone, KeyedProperties untouched; `setInterpolation [70] {type cubic, x1 0.42, y1 0, x2 0.58, y2 1}` → transition 70 reports that cubic; `setInterpolation [71] {type linear}` → 71 linear and 57 is deleted only if transition 73 no longer uses it (it still does: 57 stays). `moveKeyframe [65]` → `notKeyframe`.
  - `tests/animation.rs`: every exact-JSON `AnimationInfo` expectation gains `"events": []`.
  - `tests/ai.rs`: add `addTransition, addCondition, addEventKey` to the op set.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS; goldens clean.
- [ ] **Step 5: Commit** `feat(editor-core): add transitions, conditions and event keys; move and delete event keys`.

---

### Task 4: Preview session in the core, and the button built by compound commands

**Files:**
- Create: `core/crates/vbie-editor-core/src/play.rs`, `core/crates/vbie-editor-core/tests/{play.rs, button-sm.commands.json}`
- Modify: `core/crates/vbie-editor-core/src/{editor.rs, error.rs, preview.rs, lib.rs}`

**Interfaces:**
- Consumes: `Preview::file` (make the view available: add `pub(crate) fn view(&mut self, doc) -> Viewport`), `vbie_runtime::{Instance, PointerKind, inputs_json, events_json}`, T1–T3 commands.
- Produces: `Editor::play_*`, `EditError::NotPlaying` (Contracts; Call 10). `Editor` gains `play: Option<Play>`; `bump()` and `open` drop it; `play_draw` draws `self.play.instance` into `self.out` with the stored view (deltas after the first draw, as `draw`).
- `play_start(id)`: `id` must be a StateMachine (`unknownId` / `notStateMachine`); refuse a shared name (Call 10); `Instance::new(file, None, Some(name))` → `StateMachineNotFound` → `notStateMachine`, `NotSupported(m)` → `badCommand m`, `NoArtboard` → `noArtboard`. A second `play_start` replaces the session.
- `button-sm.commands.json`: batches 1–10 of `tests/button.commands.json` verbatim (shapes, events, animations, keys), then the button's state machine built only with the new compound commands, mirroring the fixture: `addStateMachine name "Button"`, `set <layer> name "Main"`, `addInput` bool `hover`, bool `pressed`, trigger `success`; `addState` animation 16..19 at the auto positions; `create StateEvent` (enter, press) under the Pressed state; every transition of the fixture (Contracts) with `addTransition` + `addCondition`, and `setInterpolation` cubic (0.25, 0.1, 0.25, 1) on the two hover transitions; the four listeners with `addListener … actions`. Each batch lists its `created` (as `button.commands.json` does). The fixture's Exit state is extra and unused.

- [ ] **Step 1: Write failing tests** (`tests/play.rs`)
  - `play_follows_the_button_scenario`: open `fixtures/button.vbie.json`; `play_start(58)`; `play_draw()` > 0 and `draw_list()` decodes (`vbie_draw::decode`) with a `DefinePath`; `play_events()` = `[]`. Then replay `fixtures/scenarios/button.json` (parse it with serde_json): per step apply each action (`pointer` → `play_pointer` with kinds down 0 / up 1 / move 2 / leave 3 and the step's x, y; `fireTrigger` → `play_fire_trigger`), `play_advance(step.advance)`, `play_draw()`, and assert `play_events()` parses to exactly `step.events`. Also after step 2, `play_inputs()` parses to `[{"name":"hover","type":"bool","value":true},{"name":"pressed","type":"bool","value":false},{"name":"success","type":"trigger"}]`.
  - `compound_script_builds_a_button_that_plays_the_same`: apply every batch of `button-sm.commands.json` to `Editor::new()` (each `created` asserted); `vbie_format::validate` passes; `play_start(<sm id>)` then one `play_draw()` and the same scenario replay yields every step's `events`. Undoing once per batch returns `Editor::new()`'s document.
  - `session_lifecycle`: on the button, `play_advance(0.1)` before start → `notPlaying`, Display `no preview is running`; after `play_start(58)`, `playing()` is true; `apply [set 2 name "B"]` → `playing()` false and `play_draw()` → `notPlaying`; `play_start(2)` → `notStateMachine`; `play_start(99)` → `unknownId`; after `addStateMachine name "Button"`, `play_start(58)` → `bad command: another state machine is also named "Button"`; `play_pointer(7, 0, 0)` → `bad command: unknown pointer kind 7`; `play_set_bool("nope", true)` → `Ok(false)`; `play_stop()` → `playing()` false; `undo()` while playing also stops it.
  - `play_does_not_disturb_the_editor_draw`: on the button, `draw(None, 0)` bytes A; `play_start(58)`, `play_draw()`, `play_stop()`, `invalidate_draw()`, `draw(None, 0)` equals A.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test play` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces; write the JSON script (ids taken from each batch's real `created`).
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS; goldens clean; `cargo tree -i vbie-editor-core --workspace -e normal` per Global Constraints.
- [ ] **Step 5: Commit** `feat(editor-core): preview state machines in a play session; build the button with compound commands`.

---

### Task 5: WASM and TS bridge

**Files:**
- Modify: `core/crates/vbie-editor-wasm/src/lib.rs`, `editor/src/core/{types.ts, editor-core.ts}`, `editor/test/editor-core.test.ts`, and every editor test that builds an `AnimationInfo` literal (add `events: []`; today: `timeline.test.tsx`, `design-panel.test.tsx`, `keys.test.ts`, `graph-editor.test.tsx`, `graph.test.ts`, `timeline-rows.test.tsx`, `animate.test.ts`, `timeline-model.test.ts`)

**Interfaces:**
- Consumes: T1–T4 Rust APIs.
- Produces: the WASM API and TS API of Contracts. `EditorCore` keeps `#playing` (set by `playStart`, cleared by `playStop`, `open` and a `notPlaying` error). `drawList()` while playing calls `play_draw()` and builds the view from `memory.buffer` after the call, as today.

- [ ] **Step 1: Write failing tests**
  - `vbie-editor-wasm` native tests: `play_round_trip`: open the button bytes; `play_start_json(58)` Ok; `play_draw_json()` → n > 0; `play_events_json()` → `"[]"`; `play_start_json(2)` → Err whose `error_json` code is `notStateMachine`.
  - `editor-core.test.ts` (skipIf the WASM is not built): `state_machine_bridge`: open `fixtures/button.vbie.json`; `stateMachines()[0].layers[0].transitions.length === 8`; `events().map((e) => e.name)` → `['press', 'success']`; `animations()[3].events` → `[{id: 56, eventId: 15, time: 0.4}]`; `apply([{op: 'addInput', stateMachineId: 58, kind: 'number'}])` → `[94]`.
  - `play_bridge`: `playStart(58)` notifies once and `playing` is true; `drawList().length > 0`; `playPointer(POINTER.move, 100, 100)` true; `playAdvance(0.1)` true and notifies; `playInputs()[0]` is `{name: 'hover', type: 'bool', value: true}`; `playFireTrigger('success')`, `playAdvance(0.2)`, `playAdvance(0.25)` → `playEvents()` equals `[{name: 'success', payload: 'done'}]`; `apply([{op: 'set', id: 2, key: 'name', value: 'B'}])` then `playAdvance(0.1)` throws `EditorError` code `notPlaying` and `playing` is false.
- [ ] **Step 2:** `cargo test -p vbie-editor-wasm`; `scripts/build-editor-wasm.sh && pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt; `scripts/build-editor-wasm.sh`; `pnpm --filter @vbie/editor test`, `exec tsc --noEmit`, `lint`, `build` → PASS.
- [ ] **Step 5: Commit** `feat(editor): bridge state machine commands, queries and the play session`.

---

### Task 6: Bottom tabs, State Machine panel, graph rendering, selection and delete

**Files:**
- Create: `editor/src/app/machine.ts`, `editor/src/panels/{sm-graph.ts, BottomPanel.tsx, StateMachinePanel.tsx, StateGraph.tsx}`, `editor/test/{machine.test.ts, sm-graph.test.ts, state-machine-panel.test.tsx}`
- Modify: `editor/src/{store/ui.ts, app/App.tsx, app/theme.css, panels/Timeline.tsx}`

**Interfaces:**
- Consumes: `EditorCore.{stateMachines, animations, apply}`, `edit`, the timeline's `Tabs` component.
- Produces: `BottomTab`, `GraphSel`, the T6 `UiState` fields, `pruneMachine`, `NODE_W`, `NODE_H`, `GraphNode`, `GraphEdge`, `graphNodes`, `border`, `edgePath`, `graphEdges` (TS UI contracts).
  - `Timeline.tsx`: export `Tabs`, generalized to `items: { id: number; name: string }[]` with a `noun` prop (`'animation'` | `'layer'`) for its `Delete <noun> <name>` labels; the Timeline root loses `grid-area` (BottomPanel owns it).
  - `BottomPanel({ core, ui, edit, anims, machines, nodes })`: grid area `timeline` (row 264 px in `.app.animate`), a `role="tablist"` strip with tabs `Timeline` and `State Machine` (`aria-selected`), then `<Timeline>` or `<StateMachinePanel>`.
  - `StateMachinePanel({ core, ui, edit, anims, machines })`: a left column (240 px, scrolls) with the machine header: `<select aria-label="State machine">` (blurs), a `Name` text field (Enter/blur commits `set name`, Esc reverts), `+` (`aria-label="Add state machine"`: `addStateMachine`, then `ui.machine` = its id) and `×` (`aria-label="Delete state machine <name>"`); the centre: layer `Tabs` (`+` → `addLayer {stateMachineId}`, select → `ui.layer`) above `StateGraph`. With no machine the centre shows a hint and the `+`.
  - `StateGraph({ layer, nodes, edges, ui, edit, core })`: root `<div tabIndex={0} aria-label="State machine graph">` holding an `<svg>` (view transform from local state `{x: 0, y: 0, zoom: 1}`; T7 adds zoom/pan). Each node is a `<g role="button" aria-label="State <label>" aria-pressed>` (rect `NODE_W × NODE_H` centred on x, y; fixed nodes dim); each edge a `<g role="button" aria-label="Transition <from> → <to>">` with an arrow marker and a 10 px transparent hit stroke. A press on a node/edge sets `ui.graphSel`; a click on empty space clears it. The root's `keydown` handles ⌫/Delete: a selected transition or non-fixed state → `edit(() => core.apply([{op: 'delete', id}]))`, `graphSel: null`; a fixed state → status `Entry, Any and Exit states cannot be deleted`; it stops propagation of every key it sees outside editable targets (as the timeline does), so the canvas never nudges or deletes from the graph.
  - App: compute `machines = useMemo(() => core.stateMachines(), [core, revision])`; call `pruneMachine(ui, core.stateMachines())` next to `pruneAnimation` in the core subscription and on open (after setting `machine: null, layer: null, graphSel: null`); a canvas `pointerdown` and a layer selection set `graphSel: null`; render `BottomPanel` where `Timeline` was.
  - `edgePath`: the segment between the two rect borders (`border`), shifted by `offset` px along the left-hand normal `(−dy, dx)/|d|` of the direction a→b; `path` `M<x0> <y0> L<x1> <y1>`, `mid` its midpoint. `a.id === b.id` → a loop above the node: `M<x−10> <y−18> C<x−30> <y−60> <x+30> <y−60> <x+10> <y−18>`, mid `[x, y − 48]`. `graphEdges` uses offset 6 when a reverse transition exists, else 0. Numbers print as JS numbers (no rounding).

- [ ] **Step 1: Write failing tests**
  - `sm-graph.test.ts` (a `LayerInfo` literal of the button layer with states 63, 64, 65, 66 and transitions 70, 71, 73; anims Idle 16 / Hover 17):
    - `graph_nodes_label_and_fix`: labels `['Entry', 'Any State', 'Idle', 'Hover']`, `fixed` `[true, true, false, false]`; a blend1D state on input `level` → `Blend level`; an AnimationState on a missing animation → `?`.
    - `border_clips_to_the_rect`: `border({x: 0, y: 0, …}, [100, 100])` → `[18, 18]`; toward `[100, 0]` → `[60, 0]`.
    - `edge_path_offsets_and_loops`: nodes A (80, 60), B (400, 60): `edgePath(A, B, 0).path === 'M140 60 L340 60'`; offset 6 → `'M140 66 L340 66'`; `edgePath(B, A, 6).path === 'M340 54 L140 54'`; `edgePath(A, A, 0).path === 'M70 42 C50 0 110 0 90 42'`, mid `[80, 12]`.
    - `graph_edges_offset_pairs`: 71 and 73 get offset 6 (paths differ), 70 gets 0; labels `Idle → Hover`, `Entry → Idle`.
  - `machine.test.ts` `prune_machine`: `{machine 9, layer 3, graphSel {state 4}}` + the button machine → `{machine 58, layer 62, graphSel null}`; `{machine 58, layer 62, graphSel {transition 71}}` unchanged (no `ui.set` call); machines `[]` → all null.
  - `state-machine-panel.test.tsx` (fake core recording `apply` and returning `[94]`; machines = the button's literal; `ui.tab 'stateMachine'`, machine 58, layer 62):
    - `bottom_tabs_switch`: with `tab 'timeline'` the `Timeline` region shows; clicking tab `State Machine` sets `ui.tab` and shows `State machine graph`.
    - `machine_header`: `Add state machine` → `apply([{op: 'addStateMachine'}])` and `ui.machine === 94`; typing `Btn` + Enter in `Name` → `apply([{op: 'set', id: 58, key: 'name', value: 'Btn'}])`; Esc reverts with no apply; `Delete state machine Button` → `apply([{op: 'delete', id: 58}])`.
    - `layer_tabs`: tab `Main` is selected; `+` → `apply([{op: 'addLayer', stateMachineId: 58}])` and `ui.layer === 94`; `Delete layer Main` → `delete 62`; double-click rename `Top` + Enter → `set name`.
    - `graph_renders_nodes_and_edges`: buttons `State Entry`, `State Idle`, `Transition Idle → Hover` exist.
    - `select_and_delete_stay_in_the_graph` (Review Focus 5): click `State Idle` → `graphSel {state, 65}`; focus the graph, `Backspace` → `apply([{op: 'delete', id: 65}])`, `graphSel null`, and a window `keydown` spy is not called. Click `Transition Idle → Hover`, `Delete` → `delete 71`. Select `State Entry`, `Backspace` → no apply, status `Entry, Any and Exit states cannot be deleted`. With focus on `document.body`, `Backspace` reaches the window spy and applies nothing here. A click on empty graph → `graphSel null`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `exec tsc --noEmit`, `lint`, `build` → PASS. In-app browser (`pnpm --filter @vbie/editor dev`, a free port) with `fixtures/button.vbie.json`: Animate mode → State Machine tab shows six nodes on the auto grid and eight arrows (the hover pair as two parallel arrows); add/rename/delete a machine and a layer (each one ⌘Z).
- [ ] **Step 5: Commit** `feat(editor): add the state machine panel with machines, layer tabs and the graph`.

---

### Task 7: Graph gestures — move nodes, connect transitions, add states, zoom and pan

**Files:**
- Modify: `editor/src/panels/{sm-graph.ts, StateGraph.tsx}`, `editor/src/app/theme.css`, `editor/test/sm-graph.test.ts`
- Create: `editor/test/state-graph.test.tsx`

**Interfaces:**
- Consumes: T6 graph model, `LiveEdit`, `edit`, `camera.ts` (`wheel`, `toArtboard`, `zoomToRect` work on any `{x, y, zoom}`).
- Produces: `nodeAt`, `fitView` (TS UI contracts). `StateGraph` gains a `live: LiveEdit` (one per `StateMachinePanel`, created like the DesignPanel's and committed on unmount) and:
  - **Node drag** (Review Focus 1): press on a node captures the pointer and selects it; moves call `edit(() => live.change(() => [{op: 'set', id, key: 'x', value: x0 + dx}, {op: 'set', id, key: 'y', value: y0 + dy}], 'preview'), live)` with `dx, dy` = client delta / zoom, rounded to integers; pointer-up re-applies with `'commit'`. A drag whose delta returns to 0 calls `live.cancel()`. Listens on window; Esc, pointer-cancel, lost capture, window blur, a second pointer and unmount call `live.cancel()`. While it runs a capture-phase window `keydown` stops every key but Esc and a capture-phase `copy`/`paste` listener stops those events.
  - **Connect** (Review Focus 2): each non-exit node shows a port circle on its right edge (`aria-label="Connect <label>"`); a press there starts a rubber band (a dashed line, UI state only, same gate and cancel paths); on pointer-up `nodeAt` the graph point: an Animation/Blend/Exit node → `edit(() => { const [id] = core.apply([{op: 'addTransition', fromId, toId}]); ui.set({graphSel: {kind: 'transition', id}}) })`; Entry/Any → status `Transitions cannot end at Entry or Any`; empty → nothing.
  - **Add states**: a graph toolbar with `<select aria-label="Add animation state">` (the animations; blurs) → `addState {layerId, kind: 'animation', x, y, animationId}` at the visible centre (graph coords of the view centre, rounded), then select it; `Add blend state` (disabled without a number input) → `addState kind 'blend1D'` with the first number input; `Add entry state` / `Add any state` / `Add exit state` buttons only for kinds the layer lacks.
  - **Zoom/pan**: wheel → `view = wheel(view, …)` (⌘/Ctrl+wheel zooms about the pointer, plain wheel pans, as on the canvas); a drag on empty space pans (UI only; a press without movement clears the selection); `Fit` button → `fitView(nodes, width, height)`. Width/height from a ResizeObserver, 600 × 200 while it reads 0 (jsdom). In jsdom `getBoundingClientRect` is 0, so client coordinates are graph coordinates at the default view.
  - `nodeAt`: the last node (top-most) whose rect contains `p`. `fitView`: `zoomToRect` of the nodes' bounding box (each node's rect), padding 24; no nodes → `{x: 0, y: 0, zoom: 1}`.

- [ ] **Step 1: Write failing tests**
  - `sm-graph.test.ts`: `node_at`: A (80, 60) → `nodeAt([A], [139, 77])` is A, `[141, 60]` → null; overlapping nodes return the later one. `fit_view`: one node at (60, 18) in a 168 × 84 view → zoom 1 and the node centred (`{x: 24, y: 24, zoom: 1}`).
  - `state-graph.test.tsx` (fake core recording `begin/apply/commit/rollback`; the button layer literal):
    - `node_drag_is_one_live_edit`: press `State Idle` at (400, 60), move to (440, 80), up → calls `begin, apply([{op:'set',id:65,key:'x',value:440},{op:'set',id:65,key:'y',value:80}]), rollback, begin, apply(same), commit`. A press and release without movement → no core call, `graphSel {state, 65}`. A drag to (440, 80) and back to (400, 60), then up → ends in `rollback`, no `commit`. A drag cancelled with Esc → `rollback`, no `commit`; with `pointercancel` → the same.
    - `graph_drag_gate` (Review Focus 1): mid-drag, window `keydown` `Backspace` and `z` with `metaKey` do not reach a bubbling window spy and nothing is applied; a dispatched `paste` event does not reach a window `paste` spy; after up, `Backspace` on the focused graph deletes again.
    - `connect_creates_one_transition` (Review Focus 2): press `Connect Idle`, move to (560, 60), up → exactly one `apply([{op: 'addTransition', fromId: 65, toId: 66}])` and `graphSel {transition, 94}`; to (80, 60) (Entry) → no apply, status `Transitions cannot end at Entry or Any`; to (330, 120) (empty) → nothing; Esc mid-band → nothing.
    - `add_states`: pick `Hover` in `Add animation state` → `apply([{op: 'addState', layerId: 62, kind: 'animation', x: 300, y: 100, animationId: 17}])`, `graphSel {state, 94}`, select blurred. `Add blend state` is disabled (no number input); `Add exit state` shows (the button layer has none) and `Add entry state` does not.
    - `zoom_and_pan`: a wheel with `ctrlKey` and `deltaY -50` scales the svg's view group transform (zoom 2); a drag on empty space from (330, 120) to (350, 130) moves it by (20, 10) and applies nothing; `Fit` restores a transform containing every node.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app: drag nodes (each one ⌘Z), connect Idle → Hover, add a state from the select, zoom with the wheel and pan; press ⌘Z mid-drag (nothing happens until release).
- [ ] **Step 5: Commit** `feat(editor): move graph nodes, connect transitions, add states, zoom and pan`.

---

### Task 8: State machine inspector — states, transitions, conditions

**Files:**
- Create: `editor/src/panels/{SmInspector.tsx, Conditions.tsx}`, `editor/test/sm-inspector.test.tsx`
- Modify: `editor/src/{panels/GraphEditor.tsx (export Curve, TYPES, DEFAULTS unchanged), app/App.tsx, app/theme.css}`, `editor/test/app.test.tsx`

**Interfaces:**
- Consumes: `ui.graphSel`, `StateMachineInfo`, `AnimationInfo`, `EventInfo`, `NumberField`, `Select`, `liveChange`, `Curve`/`PRESETS` (P2c graph editor), `setInterpolation` on transitions (T3).
- Produces: `SmInspector({ core, machine, layer, sel, anims, events, edit })`, rendered by App in the design column instead of `DesignPanel` while `ui.tab === 'stateMachine'` and `ui.graphSel` resolves in `ui.layer`. One `LiveEdit` owned by the inspector (as the DesignPanel does). Every change runs through `edit`; field scrubs through `liveChange(edit, live)`.
  - **Animation state**: `Animation` select (→ `set animationId`), `Speed` NumberField (→ `set speed`, step 0.1), **State events** list: rows `<event name>` with a `When` select (`enter`/`exit` → `set when`) and `×` (`aria-label="Delete state event <name>"` → `delete`); `<select aria-label="Add state event">` (events) → `create {type: 'StateEvent', parentId: state, props: {eventId, when: 'enter'}}`.
  - **Blend state**: `Input` select (number inputs → `set inputId`), rows per BlendAnimation (`Animation` select → `set animationId`, `Value` NumberField → `set value`, `×` → `delete`), `Add blend animation` → `create {type: 'BlendAnimation', parentId, props: {animationId: anims[0].id, value: max value + 1, or 0 when empty}}`; plus the State events list.
  - **Entry/Any/Exit**: a heading only (`Entry state` / `Any state` / `Exit state`).
  - **Transition**: heading `<from> → <to>`; `Duration` (s, min 0, step 0.01), `Exit time` (min 0, step 0.05), `Interruptible` checkbox (→ `set interruptible`); a **Curve** block: a type select (Linear, Hold, Cubic, Elastic, Spring as the P2c graph editor, blurs), preset buttons (`PRESETS`), and for cubic the `Curve` (handle drag = one LiveEdit) — each change applies `setInterpolation {ids: [transition], interpolation}`; then `Conditions`.
  - `Conditions({ transition, inputs, change })`: one row per condition: input select restricted to inputs of the same type (→ `set inputId`), op select (bool: `Is`=equal / `Is not`=notEqual; number: `<` `≤` `=` `≠` `≥` `>` → the six `ConditionOp`s; trigger: none) → `set op`, number `Value` NumberField → `set value`, `×` (`aria-label="Delete condition <input name>"`) → `delete`; `<select aria-label="Add condition">` (all inputs) → `addCondition {transitionId, inputId}`.

- [ ] **Step 1: Write failing tests**
  - `sm-inspector.test.tsx` (fake core; the button machine literal; anims Idle/Hover/Pressed/Success; events press/success):
    - `animation_state_fields`: sel state 65: `Animation` shows `Idle`; pick `Hover` → `apply([{op: 'set', id: 65, key: 'animationId', value: 17}])`, select blurred; `Speed` `2` + Enter → `set speed 2`. Sel 67: row `press` with `When` `enter`; pick `exit` → `set id 68 when 'exit'`; `Delete state event press` → `delete 68`; `Add state event` pick `success` → `apply([{op: 'create', object: {type: 'StateEvent', parentId: 67, props: {eventId: 15, when: 'enter'}}}])`.
    - `blend_state_fields` (a blend1D literal 95 on input 94 with BlendAnimation 96 value 0): `Value` `0.5` + Enter → `set 96 value 0.5`; `Add blend animation` → `create BlendAnimation {parentId 95, props {animationId 16, value 1}}`; `Input` lists only number inputs.
    - `transition_fields`: sel transition 71: heading `Idle → Hover`; `Duration` `0.2` + Enter → `set duration 0.2`; `Exit time` `0.5` + Enter → `set exitTime 0.5`; `Interruptible` click → `set interruptible false`; preset `Ease out` → `apply([{op: 'setInterpolation', ids: [71], interpolation: {type: 'cubic', x1: 0, y1: 0, x2: 0.58, y2: 1}}])`; drag `Handle 1` → `begin, apply, rollback, begin, apply, commit`.
    - `conditions_list`: transition 77 shows rows `pressed` (op `Is not`) and `hover` (op `Is`); pick `Is` on the first → `set 78 op 'equal'`; `Add condition` pick `success` → `apply([{op: 'addCondition', transitionId: 77, inputId: 61}])`; `Delete condition hover` → `delete 79`; a number condition shows six ops and a `Value` field; a trigger condition shows neither.
    - `fixed_states_show_a_heading`: sel 63 → `Entry state`, no fields.
  - `app.test.tsx` (real core, skipIf not built):
    - `right_panel_switches_to_state_machine_context`: open the button, Animate mode, tab `State Machine`, click `State Idle` → the design column shows the `Animation` select; a canvas press → the DesignPanel is back (`graphSel` null).
    - `deleting_an_animation_prunes_the_graph` (Review Focus 3): with `State Idle` selected, delete animation `Idle` on the timeline tab (`Delete animation Idle`) → `ui.graphSel === null`, `core.stateMachines()[0].layers[0].states` has no 65; ⌘Z → state 65 and transitions 70, 71, 73, 80, 84 are back.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app: select a transition, change duration by scrubbing (one ⌘Z), shape its curve, add and edit conditions; select a state and add a state event.
- [ ] **Step 5: Commit** `feat(editor): inspect states, transitions and conditions`.

---

### Task 9: Inputs and Events panels; the Events row on the timeline

**Files:**
- Create: `editor/src/panels/{InputsPanel.tsx, EventsPanel.tsx}`, `editor/test/inputs-events.test.tsx`
- Modify: `editor/src/panels/{StateMachinePanel.tsx, timeline-model.ts, TimelineRows.tsx, Timeline.tsx}`, `editor/src/app/{App.tsx, theme.css}`, `editor/test/{timeline-model.test.ts, timeline-rows.test.tsx}`

**Interfaces:**
- Consumes: `addInput`, `addEvent`, `addEventKey`, widened `moveKeyframe`/`deleteKeyframe` (T3), `EditorCore.events()`, the timeline's row/selection/drag code.
- Produces: `InputsPanel({ machine, edit, core, ui })`, `EventsPanel({ events, edit, core })`, both in the State Machine panel's left column under the machine header (Inputs, then Events); `eventRow` (TS UI contracts).
  - Inputs: header `Inputs` with `<select aria-label="Add input">` (Bool, Number, Trigger; blurs) → `addInput {stateMachineId, kind}`. Rows: the name (double-click renames inline: Enter/blur commits `set name`, Esc reverts; a name another input of the machine has → no apply, status `An input named "<name>" already exists`, Call 13), the default (bool: checkbox `Default <name>` → `set boolValue`; number: `NumberField` → `set value`; trigger: none), `×` (`aria-label="Delete input <name>"`) → `delete`.
  - Events: header `Events` with `+` (`aria-label="Add event"`) → `addEvent`. Rows: name (inline rename as above, no uniqueness rule), `Payload` text field (Enter/blur → `set payload`, Esc reverts), `×` (`aria-label="Delete event <name>"`).
  - Timeline: App passes `events` (`core.events()` per revision) to `Timeline` → `TimelineRows`. The first row is `eventRow(anim, events)`: `{ id: -1, label: 'Events', kind: 'event', keys: anim.events.map(({id, time}) => ({id, time})) }`, or no row when the document has no Event. It has no segment lines; its ◆ are `aria-label="Event key <event name> <time>s"` and join `ui.keys` selection, marquee, drag (`moveKeyframe` with the group clamp) and ⌫ (`deleteKeyframe`) exactly as keyframes do. Its label cell holds `<select aria-label="Add event key">` (events; blurs) → `edit(() => core.apply([{op: 'addEventKey', animationId, eventId, time: ui.time}]))`.

- [ ] **Step 1: Write failing tests**
  - `inputs-events.test.tsx` (fake core; the button machine; events press/success):
    - `inputs_panel`: `Add input` pick `Number` → `apply([{op: 'addInput', stateMachineId: 58, kind: 'number'}])`; double-click `hover`, type `over` + Enter → `set 59 name 'over'`; rename `hover` to `pressed` → no apply, status `An input named "pressed" already exists`; `Default hover` click → `set 59 boolValue true`; a number input's field `2` + Enter → `set value 2`; `Delete input success` → `delete 61`.
    - `events_panel`: `Add event` → `apply([{op: 'addEvent'}])`; rename `press` → `tap`; `Payload` of `success` `ok` + Enter → `set 15 payload 'ok'`; `Delete event press` → `delete 14`.
  - `timeline-model.test.ts` `event_row`: the button's Success anim (with `events [{id 56, eventId 15, time 0.4}]`) and events → `{id: -1, label: 'Events', kind: 'event', keys: [{id: 56, time: 0.4}]}`; events `[]` → null.
  - `timeline-rows.test.tsx` (Success anim, duration 0.5, scale 600): `event_keys_follow_the_timeline_rules`: ◆ `Event key success 0.4s` exists; click → `keys [56]`; drag +30 px → `begin, apply([{op: 'moveKeyframe', ids: [56], delta: 0.05}]), rollback, begin, apply(same), commit`; a drag far right clamps to `delta 0.1`; with the timeline focused, `Backspace` → `apply([{op: 'deleteKeyframe', ids: [56]}])`. `Add event key` pick `press` with `ui.time 0.25` → `apply([{op: 'addEventKey', animationId: 19, eventId: 14, time: 0.25}])`, select blurred.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app: add/rename/delete inputs and events; on the timeline add an event key, drag it, delete it (each one ⌘Z).
- [ ] **Step 5: Commit** `feat(editor): add the inputs and events panels and the timeline's event keys`.

---

### Task 10: Listeners panel

**Files:**
- Create: `editor/src/panels/ListenersPanel.tsx`, `editor/test/listeners.test.tsx`
- Modify: `editor/src/panels/StateMachinePanel.tsx` (right column, 280 px), `editor/src/app/theme.css`

**Interfaces:**
- Consumes: `addListener`, `addListenerAction` (T2), `TreeNode` (`core.tree()`), `ui.selection`, `Select`, `NumberField`.
- Produces: `ListenersPanel({ machine, tree, events, selection, edit, core })`:
  - Header `Listeners` with `+` (`aria-label="Add listener"`): target = the first selected node of type Shape/Group/Image, else the first such node of the tree in pre-order; none → status `Add a shape first` → `addListener {stateMachineId, targetId}`.
  - One card per listener: `Target` select (Shape/Group/Image nodes in pre-order, indented by depth with non-breaking spaces; → `set targetId`), `Pointer` select (`down`, `up`, `enter`, `exit`, `move` → `set pointerEvent`), actions, `×` (`aria-label="Delete listener <index + 1>"`).
  - Action rows: setBool → bool-input select (`set inputId`) + `Change` select (`setTrue`, `setFalse`, `toggle` → `set boolChange`); setNumber → number-input select + `Value` NumberField (`set value`); fireTrigger → trigger-input select; fireEvent → event select (`set eventId`); `×` (`aria-label="Delete action"`). `<select aria-label="Add action">` with `Set bool`, `Set number`, `Fire trigger`, `Fire event`, each disabled when no input/event of that kind exists → `addListenerAction {listenerId, action}` with the first matching input or event (setNumber with `value: 0`). All selects blur.

- [ ] **Step 1: Write failing tests** (`listeners.test.tsx`; fake core; the button machine; tree Artboard 1 → Body 2 (Shape), Check 6 (Shape))
  - `add_listener_targets_the_selection`: selection `[6]` → `apply([{op: 'addListener', stateMachineId: 58, targetId: 6}])`; selection `[]` → `targetId 2`; an empty tree → no apply, status `Add a shape first`.
  - `listener_fields`: card 1 shows `Target` `Body`, `Pointer` `enter`; pick `Check` → `set 85 targetId 6`; pick `down` → `set 85 pointerEvent 'down'`; `Delete listener 1` → `delete 85`.
  - `actions`: card 2 has two `setBool` rows; `Change` → `toggle` on the first → `set 88 boolChange 'toggle'`; its input select lists only `hover` and `pressed`; `Delete action` on it → `delete 88`; `Add action` pick `Fire event` → `apply([{op: 'addListenerAction', listenerId: 87, action: {type: 'fireEvent', eventId: 14}}])`; `Set number` is disabled (no number input); with a number input 94 added to the literal, `Set number` → `action {type: 'setNumber', inputId: 94, value: 0}`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app with the button: the four listeners show; add a listener on the Check, set it to `up` with a `Fire event`, then delete it (one ⌘Z each).
- [ ] **Step 5: Commit** `feat(editor): add the listeners panel`.

---

### Task 11: Preview mode

**Files:**
- Create: `editor/src/app/preview.ts`, `editor/test/preview.test.ts`
- Modify: `editor/src/{store/ui.ts, app/shortcuts.ts, app/edit.ts, app/Toolbar.tsx, app/App.tsx, app/theme.css, viewport/Viewport.tsx, panels/InputsPanel.tsx, panels/StateMachinePanel.tsx}`, `editor/test/{shortcuts.test.ts, edit.test.ts, toolbar.test.tsx, viewport.test.tsx, app.test.tsx}`, `editor/AGENTS.md` (Preview rules)

**Interfaces:**
- Consumes: `EditorCore.play*` (T5), `POINTER`, `InputsPanel` (T9).
- Produces: `ui.preview`, `ui.log`, `pointerKinds`, `appendLog`, `stepPreview`, `startPreview`, the `preview` action, `allowedInPreview` (TS UI contracts; Call 12).
  - `shortcuts.ts`: `SHIFT` gains `['Space', 'preview']`; `keepsPlaying` treats `preview` as a playback key.
  - `Viewport`: in `keydown`, ⇧Space (not repeat, not editable) runs `actions.preview` *before* the Space-pan branch; plain Space still pans. New prop `preview?: (kind: PointerKind, p: Pt2) => void`: while set, the tool is ignored; canvas `pointerdown`/`pointerup`/`pointermove`/`pointerleave`/`pointercancel` map through `pointerKinds` and call it with `toArtboard(camera, point)` (Space-held hand panning and the wheel still work); only `allowedInPreview` actions and Esc (→ `actions.exitPreview`) run; selection overlay and tool overlay are not drawn.
  - `pointerKinds`: `pointerdown` with `isPrimary` and `button ≤ 0` → `[down]`; `pointerup` (primary) → `[up]`, plus `leave` when `pointerType !== 'mouse'`; `pointermove` (primary) → `[move]`; `pointerleave`/`pointercancel` → `[leave]`; anything else → `[]` (ADR-0007 wrapper rules).
  - `makeEdit`: when `ui.get().preview`, set status `Leave Preview to edit` and return without running.
  - `Toolbar`: a `Preview` button (`aria-pressed={preview}`, title `Preview (⇧Space)`, disabled when `machines.length === 0`, blurs after click) calling `onPreview()`.
  - App: `enterPreview` / `exitPreview` per Call 12; `preview` toggles; the layers, design column, graph, listeners, events and timeline get `inert` while previewing; the bottom panel shows (class `.app.animate` grid, tab `stateMachine`) even in Design mode; undo/redo actions do nothing while previewing; `startPreview(core, ui)` runs while `ui.preview`; a `notPlaying` error from any play call (the core dropped the session) exits preview with status `Preview stopped`.
  - `InputsPanel` with `live` (preview): rows show `core.playInputs()` values: bool → checkbox `Live <name>` → `playSetBool`; number → `<input type="range" aria-label="Live <name>">` (min `min(0, v)`, max `max(100, v)`, step 0.01) → `playSetNumber`; trigger → button `Fire <name>` → `playFireTrigger`. No add/rename/delete. Below it, an **Event log** list of `ui.log` (`<name> <payload>`, newest last) and a `Clear` button.

- [ ] **Step 1: Write failing tests**
  - `preview.test.ts`: `pointer_kinds`: primary mouse down button 0 → `[0]`; button 2 → `[]`; non-primary → `[]`; touch up → `[1, 3]`; mouse up → `[1]`; leave/cancel → `[3]`. `append_log` keeps the last 50 of 60. `step_preview`: a fake core whose `playEvents` returns `[{name: 'press', payload: ''}]` → `ui.log` gains it; returning `[]` leaves `ui.log`'s identity unchanged.
  - `shortcuts.test.ts`: ⇧Space (code `Space`, shift) → `preview`; `allowedInPreview`: `zoomFit` and `preview` true; `undo`, `delete`, `play`, `toolRect` false.
  - `edit.test.ts` `edit_is_refused_in_preview`: `preview: true` → `run` not called, status `Leave Preview to edit`, the tool's `finish` not called.
  - `toolbar.test.tsx`: `Preview` disabled with no machines; enabled with one; click calls `onPreview`; `aria-pressed` follows `ui.preview`.
  - `viewport.test.tsx` `preview_forwards_pointers`: with `preview` set and camera `{x: 10, y: 20, zoom: 2}`, a canvas `pointerdown` at offset (30, 40) calls it with `(0, [10, 10])` and not the tool; ⇧Space calls `actions.preview`; `Backspace` runs no action.
  - `app.test.tsx` (real core, skipIf not built) `preview_blocks_edits_and_restores` (Review Focus 4): open the button; set `tool 'rect'`, `selection [2]`; click `Preview` → `ui.preview`, `core.playing`, the State Machine tab is shown, `Live hover` and `Fire success` exist, the layers container has the `inert` attribute. Record `JSON.stringify(core.stateMachines())` and `core.canUndo`; ⌘Z, `Backspace` and a rename through the (inert-bypassing) `edit` function change nothing: same JSON, same `canUndo`, status `Leave Preview to edit`. Click `Fire success`, then `stepPreview(core, ui, 0.2)` and `stepPreview(core, ui, 0.25)` → the event log shows `success done`. Esc → `ui.preview` false, `core.playing` false, `tool 'rect'`, `selection [2]`, mode and tab as before.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above; add the Preview rules to `editor/AGENTS.md` (Interaction rules: the edit gate, `inert`, Viewport forwarding and ⇧Space before Space).
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app with the button: ⇧Space enters Preview; hovering the body turns it lighter, pressing shrinks it and logs `press`, `Fire success` shows the check and logs `success done`; leaving the canvas returns to idle; Esc restores the Move tool and selection; ⌘Z inside Preview does nothing.
- [ ] **Step 5: Commit** `feat(editor): preview state machines on the canvas with live inputs and an event log`.

---

### Task 12: Walkthrough, ADR and docs

**Files:**
- Create: `docs/progress/img/p3b-graph.png`, `p3b-transition.png`, `p3b-listeners.png`, `p3b-preview.png`, `p3b-gallery-web.png`, `p3b-gallery-flutter.png`
- Modify: `docs/adr/0007-state-machine.md` (a `## P3b — Editor` decision section: Calls 1–14 each with its reason, the Review Focus rulings, and the known limitations: unconditional transitions after an input delete, first-wins duplicate names, preview re-queries per frame like playback), `editor/AGENTS.md` (folder map: `sm-graph.ts`, `StateGraph`, `StateMachinePanel`, `SmInspector`, `Conditions`, `InputsPanel`, `EventsPanel`, `ListenersPanel`, `BottomPanel`, `app/machine.ts`, `app/preview.ts`; interaction rules for graph drags), `AGENTS.md` (status: P3b done; next P3c), `core/AGENTS.md` (the new modules and the invariant "a state-machine command validates what the runtime would silently disable")

**Interfaces:**
- Consumes: everything above.

- [ ] **Step 1: Full gate** — `cargo test --workspace`, clippy, fmt, both coverage commands; `scripts/build-editor-wasm.sh && scripts/build-wasm.sh`; `pnpm -r test`; `pnpm --filter @vbie/editor exec tsc --noEmit`, `lint`, `build`; `cd runtimes/flutter && fvm flutter test`; goldens and lockfiles clean; `cargo tree -i vbie-editor-core --workspace -e normal` per Global Constraints.
- [ ] **Step 2: Walkthrough from an empty document** in the in-app browser (`pnpm --filter @vbie/editor dev` on a free port), screenshots into `docs/progress/img/p3b-*.png`:
  1. Draw the body (rectangle 140 × 56, radius 28, blue `#3B5BDB`) and the check (pen, white stroke 6, round caps, trim end 0 via the design panel).
  2. Animate mode: animations Idle, Hover (scale 1.05, `#5C7CFA`), Pressed (scale 0.95, `#2B44B0`), Success (`#2FB344`, check opacity 1, trim end 0 → 1 over 0.3 s) keyed with the ◆ toggles; Events `press` and `success` (payload `done`); a `success` event key at 0.4 s on Success.
  3. State Machine tab: machine `Button`, inputs `hover`, `pressed`, `success`; states for the four animations; the fixture's eight transitions with their conditions, durations, interruptible flags, exit time 1 on Success → Idle and an ease curve on the hover pair (`p3b-graph.png`, `p3b-transition.png`); a `press` enter event on Pressed; the four listeners on the body (`p3b-listeners.png`).
  4. Preview: hover, press (log `press`), Fire success (check draws, log `success done`) (`p3b-preview.png`).
  5. Export `.vbie` and save it as `fixtures/button-editor.vbie` **for the check only**; `pnpm --filter web-gallery dev` → pick it, state machine `Button`, hover/press/Fire success behave as in Preview (`p3b-gallery-web.png`); the Flutter gallery (`cd examples/flutter-gallery && fvm flutter run -d <simulator>`) does the same (`p3b-gallery-flutter.png`). Then **delete** `fixtures/button-editor.vbie` and confirm `git status --porcelain fixtures` is empty.
- [ ] **Step 3: Write** the ADR section and the AGENTS updates listed above.
- [ ] **Step 4: Verify** the docs render (`AGENTS.md` and ADR links resolve) and the full gate of Step 1 still passes.
- [ ] **Step 5: Commit** `docs: record the P3b state machine editor and its walkthrough`.
