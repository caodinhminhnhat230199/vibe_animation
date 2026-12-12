# vbie P3a — State machine engine and runtimes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A file can carry state machines (layers, Entry/Any/Exit/Animation/Blend1D states, transitions with conditions, exit time and cross-fade, inputs, pointer listeners, events), one engine in `vbie-runtime` plays them, and Web, React and Flutter apps drive them with `setBool` / `setNumber` / `fireTrigger`, forwarded pointers and `onEvent`. The done proof: a button fixture (idle / hover / pressed / success, plus `press` and `success` events), built by a core command script, plays one scripted interaction scenario with byte-identical draw lists on Rust, TS (WASM) and Dart (FFI), and with image goldens from `vbie-raster`. Files from older runtimes play as before, and older runtimes still play the new files' first animation.

**Architecture:** The registry gains the interaction group (keys 400–499) as a *skippable* group: its entries never raise `minRuntime`, so a 1.0 runtime skips them and plays the first animation. `vbie-runtime` builds state machine definitions next to the animation definitions (`model/state_machine.rs`, `build/state_machine.rs`) and runs them in a new `state_machine/` module owned by `Instance`. Pointer hit testing moves down from `vbie-editor-core` into a public `vbie_runtime::hit` module that both crates use. `vbie-ffi` and `vbie-wasm` expose inputs, pointer, an event drain (JSON) and reset; the TS, React and Dart wrappers add the §9 API and forward DOM / Flutter pointers in the view space they draw in.

**Tech Stack:** Rust (edition 2024, workspace `thiserror`/`serde_json`, wasm-bindgen 0.2.130, cbindgen 0.29.4), TypeScript 5.9, React 18.3.1 (`@vbie/react`, web gallery), Vitest 3.2, jsdom 31.0.1, `@testing-library/react` 16.3.3, `@napi-rs/canvas` 1.2.0, Flutter 3.47.2 (FVM), `ffi` 2.x. **No new dependency** anywhere.

**Spec:** `docs/superpowers/specs/2026-12-12-vbie-p3-design.md`, part **P3a — Engine and runtimes** (also Intent, Goals, Format additions, Core engine, Draw list and runtimes → "FFI / WASM / TS / Dart APIs" and "Conformance", Constraints). Parent: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` §3 (Interaction group), §9 (public API), §10 (platform layers). Format rules: `docs/adr/0003-format-v1.md`; draw list: `docs/adr/0004-draw-list-v1.md` (unchanged in P3a); editor: `docs/adr/0006-editor.md`. Conventions follow `docs/superpowers/plans/2026-12-12-vbie-p2c-animation.md`.

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml`; Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM. Run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.
- Workspace lints: `unsafe_code = "forbid"` (except `vbie-ffi`, where each `unsafe` item has `#[allow(unsafe_code)]` and a `// SAFETY:` comment); clippy `unwrap_used`/`expect_used` deny (allowed in tests). Errors are `thiserror` enums. No panic path reachable from file bytes, input names, pointer coordinates, `dt`, or scenario JSON. Every `extern "C"` fn wraps `catch_unwind`.
- **Rust gate** (every Rust task, in `core/`): `cargo test --workspace`; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90`; `cargo llvm-cov -p vbie-editor-core --fail-under-lines 90`; `cargo llvm-cov -p vbie-runtime --fail-under-lines 90` (new: per-crate floor for the crate that grows most).
- **Goldens:** `git status --porcelain fixtures/golden fixtures/golden-img` is empty after every task except Task 7, which only **adds** `golden/button/`, `golden-img/button/` and `golden-scenario/button/`. P1/P2 fixture files (`fixtures/*.vbie.json`, `*.vbie`) stay byte-identical (Call 1 keeps their `version` 1.0). Goldens are written only by their tests with `VBIE_UPDATE_GOLDEN=1`.
- **Additive runtime:** `Instance::new(file, ab, None)` / `advance` / `draw` / `seek` / `value` / `nodes` output is unchanged for every existing fixture. The editor keeps creating instances with no state machine.
- **Layers:** no runtime crate depends on an editor crate: `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm`, `vbie-cli`. Shared hit testing lives in `vbie-runtime` (Call 11); editor-core uses it and keeps no copy.
- ≤ ~400 changed lines per task, excluding generated files (`vbie-schema/src/generated.rs`, `runtimes/*/src/generated/`, `runtimes/flutter/lib/src/generated/`, `vbie.h`), goldens (`fixtures/golden*/`), fixtures (`fixtures/button.*`, `fixtures/scenarios/*.json`), the command script and lockfiles. A moved file is a `git mv` and must show as a rename (`git diff -M --stat`).
- Dependencies: none added. `serde_json` (workspace, locked at 1.0.157) becomes a **dev**-dependency of `vbie-runtime` (Task 7); `Cargo.lock` must not change. No npm or pub change; `pnpm-lock.yaml` and `pubspec.lock` must not change.
- Untrusted-input budgets (Call 9): `MAX_STATES = 1024` and `MAX_LISTENERS = 256` per state machine (checked at `Instance::new`); at most one transition per layer per advance; `MAX_EVENTS = 64` queued events; `MAX_POINTER_EVENTS = 32` queued pointer events with move coalescing.
- Conventional commits, local only, on `feat/p3-interaction`; never push; never commit `.superpowers/`. Commit with `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`. Stage only the task's files.
- The controller updates `docs/progress/2026-12-12-p3-progress.html` after each task; implementers do not edit it. Subagents never kill processes they did not start.

## Calls (decisions this plan makes)

1. **Interaction entries are skippable; files say their version by content.** *(Deviates from the spec's "since is 1.1, so minRuntime rises".)* ADR-0003 makes old readers refuse any file whose `minRuntime` exceeds theirs, so "since 1.1 raises minRuntime" and "an older runtime ignores state machines and plays the first animation" cannot both hold. Old readers already skip unknown types (and drop their children), so a file whose only new content is interaction objects renders correctly on them.
   - Registry `format` becomes 1.1. Every new type, property and enum value has `since: "1.1"`.
   - The 400–499 range moves from `reserved` to `groups` as `{ "name": "interaction", "range": [400, 499], "skippable": true }`. Codegen emits `skippable: bool` on Rust `TypeDef` and `PropDef` (true iff the key lies in a skippable group).
   - `Document::required_runtime` ignores skippable types and skippable properties (and their enum values). Masks (P3c) will not be skippable and will raise `minRuntime` as the spec says.
   - New `Document::format_version()`: the newest `since` of every type, property and enum value the document uses, skippable ones included, at least 1.0. Both writers write it as `version` (instead of the constant `FORMAT_MAJOR.FORMAT_MINOR`). Readers accept any minor of major 1, as before. Result: P1/P2 files keep `version 1.0` byte-identical, and the button file says `version 1.1, minRuntime 1.0`.
   - Adding a new (skippable) type as an owner of an existing property needs no `since` bump: an old reader never sees that owner. ADR-0003 records this.
2. **Registry shape** (property names are global and have one kind, so a few spec names change):
   - Reused properties, by owner widening only: `name` (StateMachine, StateMachineLayer, the three inputs, Event); `x`, `y` (all five state types: editor graph position); `speed` (AnimationState); `duration` (StateTransition; **required**, as on Animation); `interp` (StateTransition); `time` (EventKey); `value` (NumberInput, NumberCondition, ListenerNumberChange, BlendAnimation; **required**).
   - BoolInput's default is `boolValue` (bool) instead of `value`. ListenerBoolChange uses `boolChange` (enum `BoolChange`: `setFalse`, `setTrue`, `toggle`) instead of `value`.
   - One enum `ConditionOp` (`equal`, `notEqual`, `less`, `lessOrEqual`, `greater`, `greaterOrEqual`) for both conditions. BoolCondition: `equal` = "is", `notEqual` = "is not"; any other op compares `(input ? 1 : 0)` with 1, so no op is an error.
   - One `targetId` for both StateTransition (target state) and Listener (target Shape/Group); its targets are the union, and the runtime disables a wrong-kind target (Call 5).
   - `Event` is a root object (no parent), like Animation.
3. **Engine step** (`Instance::advance(dt)` with a state machine). `dt` that is not finite or is negative counts as 0; the step still runs.
   1. Apply queued pointer events in order (Call 9); listener actions change inputs and queue events.
   2. Per layer, in file order, unless the layer is at Exit: if a mix is running and its transition is not `interruptible`, skip evaluation. Otherwise take the first transition, in this order, that is enabled, whose conditions all hold (none = always) and whose exit-time gate passes: the AnyState's transitions, skipping those whose target is the current state; then the current state's. Firing queues the source's `exit` StateEvents, then the target's `enter` StateEvents, starts the target fresh (time 0, elapsed 0), and starts a mix from the old current state when `duration > 0`. At most one transition per layer per advance.
   3. Advance the current state's animations and the mix source's by `dt` × Animation `speed` × AnimationState `speed` (a non-positive product plays nothing); the mix clock by `dt`; the state's `elapsed` by the same scaled `dt`.
   4. Pose (Call 6). Then clear every trigger, regenerate dynamic paths, and return true iff any float or color slot changed value during this advance.
   - **Exit time:** `exitTime > 0` requires the current state to be an AnimationState with a resolved animation and `elapsed ≥ exitTime × duration` (`elapsed` is unwrapped, so 1.5 on a loop means one and a half loops). Otherwise the gate passes. Default 0 = no gate.
   - **Triggers** live for exactly one advance: fired between advances (or by a listener in step 1), visible to every layer in step 2, cleared at the end of that advance.
   - **Entry / Exit:** a fresh layer is at its EntryState (the first in file order; a layer without one is inert). Entering ExitState stops the layer: nothing is posed and values persist.
   - **`Instance::new` with a state machine** runs one `advance(0.0)`, so the first draw shows the initial state and its `enter` events are already queued.
4. **Inputs by name.** `set_bool`/`set_number`/`fire_trigger` write at once (visible to `get_*` immediately; transitions see them at the next advance). Unknown name, wrong kind, non-finite number, or no state machine → `false`, no change. Duplicate names: the first input in file order wins. Wrappers warn once per unknown name and never throw.
5. **Lenient build, strict budgets.** Building never fails on a valid document; an invalid reference disables the item:
   - a condition whose input is of the wrong kind or belongs to another state machine never holds;
   - a transition whose target is not a state of the same layer is disabled;
   - an AnimationState / BlendAnimation whose animation is not owned by the state machine's artboard plays nothing (a BlendAnimation is dropped);
   - a BlendState1D whose input is not a NumberInput of this state machine reads 0;
   - a Listener whose target is not a Shape or Group node of the artboard is disabled; an action with a wrong-kind input is dropped.
   - **Artboard ownership:** the artboard that owns the first animation (file order of states, then blend animations) its AnimationStates/BlendAnimations reference; none resolvable → the first artboard. `Instance::new(file, ab, Some(name))` looks only in the chosen artboard; missing → `RuntimeError::StateMachineNotFound(name)`. More than `MAX_STATES` states (Entry/Any/Exit included) or `MAX_LISTENERS` listeners → `RuntimeError::NotSupported("state machine with more than 1024 states")` / `("state machine with more than 256 listeners")`.
6. **Pose and mixing.** Values persist between advances, as today in `advance`; only keyed slots are written.
   - Not mixing: apply the current state at weight 1 (plain assignment, exactly as P1 `apply_animation`).
   - Mixing: apply the mix source at weight 1, then the current state at weight `m = interp(min(t / duration, 1))` (linear without `interp`): float `a + (b − a)·m` in f64, color `lerp_color`. When `t ≥ duration` the mix ends.
   - AnimationState: its animation's samples. BlendState1D: blend animations sorted by `value` (ties keep file order); input `v` at or below the first → the first; at or above the last → the last; else the neighbours `lo`, `hi` with `w = (v − lo.value)/(hi.value − lo.value)`, sample `lo`, then per slot of `hi` blend from `lo`'s sample (or the current slot value) toward `hi`'s by `w`. Entry/Any/Exit pose nothing.
   - The mix source is the layer's current state at firing time, also for AnyState transitions. A transition that interrupts a running mix drops the old source (a visible pop). `ponytail:` keep a snapshot pose as the source if authors hit it.
   - `PathCache` of a state-machine instance marks every path read by any animation of the artboard as dynamic.
7. **Events.** `Instance::drain_events() -> Vec<Event>` returns and clears the queue (`Event { name, payload }` from the Event object).
   - **EventKey** fires when the playhead passes its time: forward `from < t ≤ to`, backward `to ≤ t < from`, a loop wrap passes `d` then `0`, and the first moving advance after a (re)start also passes `t = 0`. Each key fires at most once per advance, in the order the playhead first meets it (a `dt` longer than a cycle fires each key once). Ties keep EventKey file order.
   - Every animation a state advances fires its keys (both blend neighbours, all blend animations); a mix source does not. Without a state machine, the first animation's keys fire too.
   - **Order** within an advance: listener events (step 1), then per layer in file order: StateEvents of its transition, then its EventKeys.
   - At most `MAX_EVENTS = 64` events wait; later ones are dropped until the host drains.
   - **Drain encoding** (FFI, WASM): compact JSON, `events_json` (Contracts). Inputs list the same way, `inputs_json`.
8. **Hit testing** = the P2 editor rule, moved down (Call 11): inside the node's fill rule, or within `stroke/2 · √|det(world)| + tolerance` of its outline, tolerance 0 for listeners. Images count as filled (`NodeView.fill` becomes `Some(NonZero)` for Images). A Group target hits when any Shape/Image node in its subtree hits. No occlusion: listeners on overlapped shapes still hit. Opacity and clipping are ignored.
9. **Pointer input.** `Instance::pointer(kind, x, y)`: `x, y` are in the view space of the last successful `draw` (inverted fit). Before any draw, with no state machine, or with non-finite coordinates → `false`, dropped.
   - Kinds: `Down = 0, Up = 1, Move = 2, Leave = 3`. *(Adds `Leave`, not in the spec: the pointer left the view or a touch ended. It counts as a miss for every listener, so `exit` fires.)*
   - Events queue (artboard coordinates) and apply at step 1 of the next advance, against the pose of the last advance. A `Move` replaces a queued `Move` at the tail. At most `MAX_POINTER_EVENTS = 32` queued; beyond → `false`.
   - Per event, per listener in file order: compute `hit`; if `hit` and not hovered → hovered, and it fires when its `pointerEvent` is `enter`; if not `hit` and hovered → not hovered, and it fires when it is `exit`; then a `down`/`up`/`move` listener fires when the event's kind matches and `hit`. Firing runs its actions in file order: bool set/toggle, number set, trigger fire, event queue.
   - Wrappers: DOM `pointerdown/up/move` → Down/Up/Move; `pointerleave`/`pointercancel` → Leave; a non-mouse `pointerup` sends Up then Leave. Flutter: `Listener` down/up/move/hover, `MouseRegion.onExit` and cancel → Leave; a non-mouse up sends Up then Leave.
   - `Instance::reset()`: with a state machine, slots back to base, inputs to defaults, layers to Entry, hover cleared, pointer and event queues cleared, then `advance(0.0)` as in `new`. Without one: `seek(<first animation>, 0.0)` and the event queue cleared.
10. **API names (§9).** Web: `setBool`, `setNumber`, `fireTrigger`, `getBool`, `getNumber`, `inputs`, `pointer`, `play`, `pause`, `reset`, and `on('event', cb)` as in §9.1. React: `onEvent` prop plus a ref handle and `useVbie()` (§9.2). Flutter: `VbieController` methods and `VbieView.onEvent` (§9.3). `getBool`/`getNumber` are additions. React and Flutter **queue** `setBool`/`setNumber`/`fireTrigger`/`reset` made before the file has loaded and apply them in order once it has (getters return `undefined`/`null` and `inputs` is empty until then).
11. **Shared hit code moves to `vbie-runtime`.** `vbie-editor-core/src/geom.rs` and `geom_tests.rs` move (`git mv`) to `vbie-runtime/src/hit.rs` and `hit_tests.rs` as `pub mod hit`; editor-core imports `vbie_runtime::hit` and its `measure::hit` calls `hit::node_hit`.
12. **Scenario conformance.** `fixtures/scenarios/<name>.json` (schema in Contracts). Runner protocol, identical in Rust, TS and Dart: create the instance; `invalidate_paths()`; draw → frame `00`; drain → must equal `initialEvents`. Then for step `i` (1-based): apply its actions in order; `advance(step.advance)`; `invalidate_paths()`; draw → frame `i` (two digits); drain → must equal `step.events`. Every frame stands alone (it carries all path and image definitions), so `vbie-raster` renders it directly. Goldens: `fixtures/golden-scenario/<name>/NN.{bin,txt,png}`. TS and Dart compare their live bytes with the Rust `.bin` (byte equality) and replay the `.bin` against `.png` with the P1 conformance rule, tolerance key `<name>`.
13. **Forward compatibility is tested twice** (Task 7): a Rust test that stripping every 400–499 object from the button leaves its first-animation frames unchanged, and `scripts/check-forward-compat.sh`, which builds `vbie-cli` from the pre-P3 commit `573fa0f` and checks that it validates the button files and dumps the same frames as today's CLI.
14. **ADR-0007 starts in P3a** with the state machine decisions (Task 13). P3c appends masks to it (the spec has P3c write all of it).

## Contracts (shared by every task)

### Registry additions (`spec/registry.json`, Task 1)

`format` → `{ "major": 1, "minor": 1 }`. Groups gain `{ "name": "interaction", "range": [400, 499], "skippable": true }` (removed from `reserved`). Every entry below has `"since": "1.1"`.

| key | type | parents |
|---|---|---|
| 400 | StateMachine | — |
| 401 | StateMachineLayer | StateMachine |
| 402 / 403 / 404 | BoolInput / NumberInput / TriggerInput | StateMachine |
| 405 / 406 / 407 | EntryState / AnyState / ExitState | StateMachineLayer |
| 408 / 409 | AnimationState / BlendState1D | StateMachineLayer |
| 410 | BlendAnimation | BlendState1D |
| 411 | StateTransition | EntryState, AnyState, AnimationState, BlendState1D |
| 412 / 413 / 414 | BoolCondition / NumberCondition / TriggerCondition | StateTransition |
| 415 | Listener | StateMachine |
| 416 / 417 / 418 / 419 | ListenerBoolChange / ListenerNumberChange / ListenerTriggerChange / ListenerFireEvent | Listener |
| 420 | Event | — |
| 421 | EventKey | Animation |
| 422 | StateEvent | AnimationState, BlendState1D |

| key | property | kind | owners | required / default | targets |
|---|---|---|---|---|---|
| 400 | `targetId` | id | StateTransition, Listener | required | AnimationState, BlendState1D, ExitState, Shape, Group |
| 401 | `inputId` | id | BlendState1D, BoolCondition, NumberCondition, TriggerCondition, ListenerBoolChange, ListenerNumberChange, ListenerTriggerChange | required | BoolInput, NumberInput, TriggerInput |
| 402 | `animationId` | id | AnimationState, BlendAnimation | required | Animation |
| 403 | `eventId` | id | EventKey, StateEvent, ListenerFireEvent | required | Event |
| 404 | `exitTime` | float | StateTransition | 0 | |
| 405 | `interruptible` | bool | StateTransition | false | |
| 406 | `op` | enum `ConditionOp` | BoolCondition, NumberCondition | `equal` | |
| 407 | `pointerEvent` | enum `ListenerEvent` | Listener | `down` | |
| 408 | `when` | enum `StateEventWhen` | StateEvent | `enter` | |
| 409 | `payload` | string | Event | `""` | |
| 410 | `boolValue` | bool | BoolInput | false | |
| 411 | `boolChange` | enum `BoolChange` | ListenerBoolChange | `setTrue` | |

Owner widening (no `since` change, Call 1): `name` += StateMachine, StateMachineLayer, BoolInput, NumberInput, TriggerInput, Event; `x`, `y` += EntryState, AnyState, ExitState, AnimationState, BlendState1D; `speed` += AnimationState; `duration`, `interp` += StateTransition; `time` += EventKey; `value` += NumberInput, NumberCondition, ListenerNumberChange, BlendAnimation.

Enums: `ConditionOp` equal 0, notEqual 1, less 2, lessOrEqual 3, greater 4, greaterOrEqual 5; `ListenerEvent` down 0, up 1, enter 2, exit 3, move 4; `StateEventWhen` enter 0, exit 1; `BoolChange` setFalse 0, setTrue 1, toggle 2.

### Runtime model (pub(crate), Task 2; later tasks consume it)

```rust
// model/state_machine.rs — indices are into the owning Vec; `usize` animation = index in ArtboardDef.animations
pub(crate) struct StateMachineDef { pub id: u32, pub name: String, pub inputs: Vec<InputDef>, pub layers: Vec<LayerDef>, pub listeners: Vec<ListenerDef> }
pub(crate) struct InputDef { pub name: String, pub default: InputValue }          // file order of the SM's input children
pub(crate) struct LayerDef { pub entry: Option<usize>, pub any: Option<usize>, pub states: Vec<StateDef> }
pub(crate) struct StateDef { pub kind: StateKind, pub transitions: Vec<TransitionDef>, pub events: Vec<(StateEventWhen, usize /* File.events */)> }
pub(crate) enum StateKind { Entry, Any, Exit,
    Animation { animation: Option<usize>, speed: f32 },
    Blend1D { input: Option<usize> /* NumberInput index */, animations: Vec<(f32, usize)> /* sorted by value, stable */ } }
pub(crate) struct TransitionDef { pub target: Option<usize>, pub duration: f32, pub exit_time: f32, pub interruptible: bool,
    pub interp: Option<Arc<dyn Interpolator + Send + Sync>>, pub conditions: Vec<ConditionDef> }
pub(crate) enum ConditionDef { Bool { input: usize, op: ConditionOp }, Number { input: usize, op: ConditionOp, value: f32 }, Trigger { input: usize }, Never }
pub(crate) struct ListenerDef { pub nodes: Vec<u32> /* target and its descendant node ids; empty = disabled */, pub event: ListenerEvent, pub actions: Vec<ActionDef> }
pub(crate) enum ActionDef { Bool { input: usize, change: BoolChange }, Number { input: usize, value: f32 }, Trigger { input: usize }, Fire { event: usize } }
pub(crate) struct EventDef { pub name: String, pub payload: String }
// ArtboardDef += state_machines: Vec<StateMachineDef>; AnimationDef += events: Vec<(f32, usize)> (sorted by time, stable);
// File += events: Vec<EventDef> (all Event objects, file order). Enums ConditionOp, ListenerEvent, StateEventWhen, BoolChange come from vbie_schema.
```

### Rust public API (`vbie-runtime`)

```rust
pub use state_machine::{Event, InputInfo, InputValue, PointerKind, events_json, inputs_json,
                        MAX_STATES, MAX_LISTENERS, MAX_EVENTS, MAX_POINTER_EVENTS};   // 1024, 256, 64, 32
pub mod hit;                                                                         // Task 6

#[derive(Debug, Clone, PartialEq)] pub struct Event { pub name: String, pub payload: String }
#[derive(Debug, Clone, Copy, PartialEq)] pub enum InputValue { Bool(bool), Number(f32), Trigger }
#[derive(Debug, Clone, PartialEq)] pub struct InputInfo { pub name: String, pub value: InputValue }
#[repr(u32)] #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PointerKind { Down = 0, Up = 1, Move = 2, Leave = 3 }
impl PointerKind { pub fn from_u32(v: u32) -> Option<PointerKind>; }
pub fn events_json(events: &[Event]) -> String;
pub fn inputs_json(inputs: &[InputInfo]) -> String;

impl Instance {
    pub fn set_bool(&mut self, name: &str, value: bool) -> bool;     // T2
    pub fn set_number(&mut self, name: &str, value: f32) -> bool;    // T2
    pub fn fire_trigger(&mut self, name: &str) -> bool;              // T2
    pub fn get_bool(&self, name: &str) -> Option<bool>;              // T2
    pub fn get_number(&self, name: &str) -> Option<f32>;             // T2
    pub fn inputs(&self) -> Vec<InputInfo>;                          // T2: file order, trigger = Trigger; [] without a state machine
    pub fn drain_events(&mut self) -> Vec<Event>;                    // T5
    pub fn pointer(&mut self, kind: PointerKind, x: f32, y: f32) -> bool;  // T6
    pub fn reset(&mut self);                                         // T6
}
// RuntimeError += StateMachineNotFound(String), Display `state machine {0:?} not found` (T2)
impl AnimationPlayer {   // T5; `advance(dt)` = `advance_crossing(dt, false, &[], &mut vec![])`
    pub fn advance_crossing(&mut self, dt: f32, fresh: bool, keys: &[f32], out: &mut Vec<usize>) -> bool;
}
pub mod hit {  // T6 (moved from editor-core geom.rs; `P = [f32; 2]`)
    pub fn path_aabb(path: &Path, m: Mat2D) -> Option<[f32; 4]>;
    pub fn flatten(path: &Path, m: Mat2D) -> Vec<Vec<P>>;
    pub fn contains(polys: &[Vec<P>], p: P, rule: FillRule) -> bool;
    pub fn distance(polys: &[Vec<P>], p: P) -> f32;
    pub fn node_hit(n: &NodeView, p: P, tolerance: f32) -> bool;   // Call 8
}
```

### JSON encodings (`events_json`, `inputs_json`)

```jsonc
[{"name":"press","payload":""},{"name":"success","payload":"done"}]          // events; "[]" when empty
[{"name":"hover","type":"bool","value":false},{"name":"level","type":"number","value":0.5},{"name":"success","type":"trigger"}]
```
No spaces. Strings escape `"` `\` as `\"` `\\`, `\n` `\r` `\t` as such, other chars below U+0020 as `\u00XX` (lowercase hex), everything else verbatim UTF-8. Numbers are Rust's `f32` `Display` (`0.5`, `1`, `-0.25`; stored numbers are always finite).

### C ABI (`vbie-ffi`, Task 8; header regenerated by cbindgen 0.29.4)

```c
bool vbie_set_bool(struct VbieInstance *inst, const char *name, bool value);
bool vbie_set_number(struct VbieInstance *inst, const char *name, float value);
bool vbie_fire_trigger(struct VbieInstance *inst, const char *name);
bool vbie_get_bool(const struct VbieInstance *inst, const char *name, bool *out_value);     // false: unknown/null; *out_value untouched
bool vbie_get_number(const struct VbieInstance *inst, const char *name, float *out_value);
struct VbieBuffer vbie_inputs(struct VbieInstance *inst);    // inputs_json; valid until the next vbie_inputs/vbie_events/free
struct VbieBuffer vbie_events(struct VbieInstance *inst);    // drains; events_json; same lifetime; "[]" when empty
bool vbie_pointer(struct VbieInstance *inst, uint32_t kind, float x, float y);   // kind 0..=3, else false
void vbie_reset(struct VbieInstance *inst);
```
`name` is nullable NUL-terminated UTF-8; null, invalid UTF-8 or a null `inst` → `false` / empty buffer / no-op. `VbieInstance` gains a `text: String` buffer. `VBIE_ERR_NOT_FOUND` covers `StateMachineNotFound`; its message becomes `artboard or state machine not found`. The SPM keep-alive table lists all 17 functions.

### WASM (`vbie-wasm` `WasmInstance`, Task 8)

```rust
pub fn set_bool(&mut self, name: &str, value: bool) -> bool;
pub fn set_number(&mut self, name: &str, value: f32) -> bool;
pub fn fire_trigger(&mut self, name: &str) -> bool;
pub fn get_bool(&self, name: &str) -> Option<bool>;       // TS: boolean | undefined
pub fn get_number(&self, name: &str) -> Option<f32>;      // TS: number | undefined
pub fn inputs(&self) -> String;                           // inputs_json
pub fn events(&mut self) -> String;                       // drains; events_json
pub fn pointer(&mut self, kind: u32, x: f32, y: f32) -> bool;
pub fn reset(&mut self);
```

### TS API (`@vbie/web`, Task 9; `@vbie/react`, Task 10)

```ts
// @vbie/web (exported from src/index.ts)
export type VbiePointerKind = 'down' | 'up' | 'move' | 'leave';
export interface VbieEvent { name: string; payload: string }
export type VbieInput =
  | { name: string; type: 'bool'; value: boolean }
  | { name: string; type: 'number'; value: number }
  | { name: string; type: 'trigger' };
class VbiePlayer {            // existing: static create(opts), play(), pause(), destroy()
  reset(): void;
  setBool(name: string, value: boolean): void;
  setNumber(name: string, value: number): void;
  fireTrigger(name: string): void;
  getBool(name: string): boolean | undefined;
  getNumber(name: string): number | undefined;
  inputs(): VbieInput[];
  pointer(kind: VbiePointerKind, x: number, y: number): void;   // canvas backing-store pixels (the draw view)
  on(type: 'event', listener: (e: VbieEvent) => void): () => void;   // returns unsubscribe
}
// src/api/pointer.ts
export const POINTER_KIND: Record<VbiePointerKind, number>;   // { down: 0, up: 1, move: 2, leave: 3 }
export function pointerKinds(domType: string, pointerType: string): VbiePointerKind[];

// @vbie/react
export interface VbieHandle {
  play(): void; pause(): void; reset(): void;
  setBool(name: string, value: boolean): void; setNumber(name: string, value: number): void; fireTrigger(name: string): void;
  getBool(name: string): boolean | undefined; getNumber(name: string): number | undefined; inputs(): VbieInput[];
}
export interface VbiePlayerProps extends Omit<CanvasHTMLAttributes<HTMLCanvasElement>, 'src'> {
  src: string; artboard?: string; stateMachine?: string; fit?: VbieFit; onEvent?: (e: VbieEvent) => void;
}
export const VbiePlayer: ForwardRefExoticComponent<VbiePlayerProps & RefAttributes<VbieHandle>>;
export function useVbie(): VbieHandle & { ref: RefObject<VbieHandle> };
```

### Dart API (`vbie_flutter`, Task 11)

```dart
// bridge/native_instance.dart
enum VbiePointer { down, up, move, leave }            // index = core kind
class VbieEvent { const VbieEvent(this.name, this.payload); final String name; final String payload; } // == and hashCode by value
sealed class VbieInput { const VbieInput(this.name); final String name; }
final class VbieBoolInput extends VbieInput { const VbieBoolInput(super.name, this.value); final bool value; }      // == by value
final class VbieNumberInput extends VbieInput { const VbieNumberInput(super.name, this.value); final double value; }
final class VbieTriggerInput extends VbieInput { const VbieTriggerInput(super.name); }
class NativeInstance {        // additions
  bool setBool(String name, bool value); bool setNumber(String name, double value); bool fireTrigger(String name);
  bool? getBool(String name); double? getNumber(String name); List<VbieInput> inputs();
  bool pointer(VbiePointer kind, double x, double y); List<VbieEvent> events(); void reset();
}
// api: VbieController (now `part of 'vbie_view.dart'`)
void reset(); void setBool(String name, bool value); void setNumber(String name, double value); void fireTrigger(String name);
bool? getBool(String name); double? getNumber(String name); List<VbieInput> get inputs;
// VbieView gains: final ValueChanged<VbieEvent>? onEvent;
// barrel adds: VbieEvent, VbieInput, VbieBoolInput, VbieNumberInput, VbieTriggerInput
```

### Scenario file (`fixtures/scenarios/<name>.json`, Task 7)

```jsonc
{
  "fixture": "button.vbie.json",          // file in fixtures/
  "artboard": "Button",                   // optional; default the first
  "stateMachine": "Button",
  "view": { "width": 200, "height": 200, "fit": "contain" },   // fit: contain | cover | fill
  "initialEvents": [],                    // optional, default []
  "steps": [
    { "actions": [ { "pointer": "move", "x": 100, "y": 100 } ], "advance": 0.05, "events": [] },
    { "actions": [ { "fireTrigger": "success" } ], "advance": 0.2, "events": [ { "name": "success", "payload": "done" } ] }
  ]
}
// action: { "pointer": "down" | "up" | "move" | "leave", "x"?: 0, "y"?: 0 } | { "setBool": name, "value": bool }
//       | { "setNumber": name, "value": number } | { "fireTrigger": name }
// "actions", "advance" (seconds) and "events" default to [], 0 and []. A failed action (returns false) fails the runner.
```

### Rust test helper (`core/crates/vbie-runtime/tests/common/mod.rs`, Task 2)

```rust
pub const SCENE: &str;   // the objects below, as JSON object lines joined by ",\n"
pub const BASIC: &str;   // the state machine below
pub fn file(objects: &str) -> Arc<File>;      // {"format":"vbie","version":{"major":1,"minor":1},"objects":[SCENE, objects]}
pub fn sm_entry(target: u32, extra: &str) -> Instance;  // Instance::new(file(BASIC + StateTransition 120 {parent 111, targetId target, duration 0} + extra), None, Some("SM")).unwrap(); target 0 = no transition 120
pub fn sm(extra: &str) -> Instance;           // sm_entry(114, extra)
pub fn x(i: &Instance) -> f32;                // value(2, X)
pub fn color(i: &Instance) -> u32;            // value(5, COLOR)
```
SCENE: Artboard 1 `Main` 100×100; Shape 2 `Box` x 50 y 50; Rect 3 40×40 (parent 2); Fill 4 (parent 2); SolidColor 5 `#FF000000` (parent 4); Animation 10 `Left` duration 1 (oneShot): KeyedProperty 11 (2, x) with Keyframe 12 {0 → 10}, KeyedProperty 13 (5, color) with KeyframeColor 14 {0 → `#FFFF0000`}; Animation 20 `Right` duration 1: KeyedProperty 21 (2, x) Keyframe 22 {0 → 90}, KeyedProperty 23 (5, color) KeyframeColor 24 {0 → `#FF0000FF`}; Animation 30 `Sweep` duration 1 loop: KeyedProperty 31 (2, x) Keyframes 32 {0 → 0}, 33 {1 → 100}.
BASIC: StateMachine 100 `SM`; BoolInput 101 `go` (boolValue false); NumberInput 102 `level` (value 0); TriggerInput 103 `fire`; StateMachineLayer 110 `L1`; EntryState 111; AnyState 112; ExitState 113; AnimationState 114 (Left), 115 (Right), 116 (Sweep). `sm`/`sm_entry` add the Entry transition 120. Tests append objects with ids ≥ 121; "A → B (`go`)" means a StateTransition (duration 0 unless stated) with one BoolCondition on `go`, op `equal` unless stated.

## Review Focus

1. **Broken or hostile graphs:** unconditional cycles, Any → current, a condition on a wrong-kind input, an AnimationState on another artboard's animation, a 1025-state machine. Expected: the engine never loops, never panics, plays predictably, and an over-budget machine is refused with a clear error. Covered by T3 `cyclic_and_invalid_graphs_stay_bounded` and T2 `budgets_are_enforced`.
2. **Huge or broken `dt`** (a tab back from 30 s in the background, `dt = 1e9`, NaN) on a looping state with EventKeys and an exit time. Expected: each key fires once, time stays finite, the exit-time transition still happens. Covered by T5 `huge_dt_fires_each_key_once` and T3 `advance_reports_changes`.
3. **Touch input:** a tap has no hover. Expected: after the finger lifts, the button goes back to idle instead of staying "hovered". Covered by T9 `touch_up_also_leaves` and T11 `a_touch_tap_ends_in_idle`.
4. **Inputs set before the file has loaded** (React effect on mount, Flutter `initState`). Expected: they apply once it loads. Covered by T10 `calls_before_load_are_queued` and T11 `controller_calls_before_load_apply_after`.
5. **An `onEvent` handler that destroys its own player** (navigate away on `success`). Expected: no crash, no later events, and the other players keep ticking. Covered by T9 `destroy_inside_an_event_listener_stops_delivery`.

---

## File Structure

```
spec/registry.json; core/tools/codegen/src/{registry.rs, emit.rs}; core/crates/vbie-schema/src/{lib.rs, generated.rs}; runtimes/{web/src,flutter/lib/src}/generated/*; core/crates/vbie-format/src/{model.rs, binary.rs, json.rs}, tests/{binary.rs, json.rs, check.rs}; runtimes/web/test/schema.test.ts; runtimes/flutter/test/schema_test.dart; docs/adr/0003-format-v1.md   # T1
core/crates/vbie-runtime/src/{model/state_machine.rs, build/state_machine.rs, build/mod.rs, build/anim.rs, model/artboard.rs, file.rs, error.rs, state_machine/mod.rs, instance.rs, lib.rs}, tests/{common/mod.rs, sm_model.rs, instance.rs}   # T2
core/crates/vbie-runtime/src/{state_machine/layer.rs, state_machine/mod.rs, instance.rs}, tests/sm_engine.rs   # T3
core/crates/vbie-runtime/src/{state_machine/pose.rs, state_machine/layer.rs, path_cache.rs}, tests/sm_mix.rs   # T4
core/crates/vbie-runtime/src/{animation/player.rs, state_machine/events.rs, state_machine/layer.rs, build/anim.rs, instance.rs}, tests/sm_events.rs   # T5
core/crates/vbie-runtime/src/{hit.rs, hit_tests.rs (git mv), state_machine/listener.rs, instance.rs}; core/crates/vbie-editor-core/src/{measure.rs, inspect.rs, lib.rs}; core/crates/vbie-runtime/tests/sm_pointer.rs; core/AGENTS.md   # T6
core/crates/vbie-editor-core/tests/{button.rs, button.commands.json}; fixtures/{button.vbie.json, button.vbie, scenarios/button.json}; fixtures/golden{,-img,-scenario}/button/*; core/crates/vbie-runtime/{Cargo.toml, tests/scenario.rs, tests/golden.rs, tests/forward_compat.rs}; core/crates/vbie-raster/tests/golden_img.rs; runtimes/web/test/{decode,conformance}.test.ts (counts); scripts/check-forward-compat.sh; .github/workflows/ci.yml; fixtures/README.md   # T7
core/crates/vbie-ffi/{src/lib.rs, include/vbie.h, tests/abi.rs}; core/crates/vbie-wasm/src/lib.rs; runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/vbie_flutter.c; runtimes/web/test/wasm.test.ts   # T8
runtimes/web/src/{api/player.ts, api/pointer.ts, index.ts}, test/{player.test.ts, pointer.test.ts}, AGENTS.md   # T9
runtimes/react/src/{VbiePlayer.tsx, useVbie.ts, index.ts}, test/{VbiePlayer.test.tsx, useVbie.test.tsx}, AGENTS.md   # T10
runtimes/flutter/lib/{vbie_flutter.dart, src/bridge/bindings.dart, src/bridge/native_instance.dart, src/api/vbie_controller.dart, src/api/vbie_view.dart}, test/{native_instance_test.dart, vbie_view_test.dart}, AGENTS.md   # T11
runtimes/web/test/{scenario.test.ts, conformance.test.ts}; runtimes/flutter/test/{scenario_test.dart, conformance_test.dart}   # T12
examples/web-gallery/src/{App.tsx, EventLog.tsx}; examples/flutter-gallery/{lib/main.dart, lib/interaction.dart, test/interaction_test.dart}; docs/adr/0007-state-machine.md; AGENTS.md; core/AGENTS.md   # T13
```

---

### Task 1: Registry, codegen and the skippable interaction group

**Files:**
- Modify: `spec/registry.json`, `core/tools/codegen/src/{registry.rs, emit.rs}`, `core/crates/vbie-schema/src/lib.rs`, `core/crates/vbie-format/src/{model.rs, binary.rs, json.rs}`, `core/crates/vbie-format/tests/{binary.rs, json.rs, check.rs}`, `runtimes/web/test/schema.test.ts`, `runtimes/flutter/test/schema_test.dart`, `docs/adr/0003-format-v1.md`
- Generated (run `cargo run -p vbie-codegen`): `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`

**Interfaces:**
- Produces: the registry entries (Contracts), `vbie_schema::{TypeDef, PropDef}.skippable: bool`, `types::STATE_MACHINE` … `props::BOOL_CHANGE`, enums `ConditionOp`, `ListenerEvent`, `StateEventWhen`, `BoolChange`; `Document::format_version()` (pub(crate)); writers stamp `version` by content (Call 1).
- Codegen: `RawRange` gains `#[serde(default)] skippable: bool` (groups only; `reserved` keeps its shape).
- ADR-0003: replace "The writer emits version 1.0" with the content rule; in "Evolving v1" add the skippable-group paragraph and the owner-widening rule (Call 1).

- [ ] **Step 1: Write failing tests**
  - codegen `registry.rs`:
    - `real_registry_is_valid`: counts `(52, 77, 13)`.
    - `rejects_reserved_key`: key `500` → `key 500 is reserved for text`.
    - `since_defaults_and_is_validated`: every type with key < 400 is `(1, 0)`, every type ≥ 400 is `(1, 1)`. Bad `since` `"1.2"` and `"0.9"` → `must be between 1.0 and the format version 1.1`.
    - `interaction_group_is_skippable`: `STATE_MACHINE`, `EVENT_KEY` and the properties `TARGET_ID`, `BOOL_CHANGE` are skippable; `SHAPE`, `NAME`, `VALUE` are not.
  - `vbie-format/tests/binary.rs`:
    - `writers_stamp_the_newest_entry_as_version`: a doc with only an Artboard → header bytes `[4..12]` = `[1,0,0,0,1,0,0,0]`, and JSON has `"version": { "major": 1, "minor": 0 }`. The same doc plus `StateMachine {id 2, name "SM"}` and `BoolInput {id 3, parentId 2, name "go", boolValue true}` → `[1,0,1,0,1,0,0,0]`, and JSON has `"version": { "major": 1, "minor": 1 }` and `"minRuntime": { "major": 1, "minor": 0 }`.
    - `writers_raise_min_runtime_to_newest_entry_used` stays green.
    - Tests that expected `UnsupportedVersion(v(1, 1))` now use `minRuntime` 1.2 and expect `v(1, 2)`.
  - `vbie-format/tests/check.rs`:
    - `interaction_objects_validate`: StateMachine, a layer, Entry + AnimationState, and a transition `targetId` → the AnimationState, all pass `validate`.
    - A transition whose `targetId` is a Fill → `WrongParentType`, `expected == "AnimationState or BlendState1D or ExitState or Shape or Group"`.
  - Web `schema.test.ts` `p3a_keys`: `TypeKey.StateMachine === 400`, `PropertyKey.targetId === 400`, `ConditionOp.greaterOrEqual === 5`. Dart `schema_test.dart` `p3a keys`: `TypeKey.stateMachine == 400`, `ListenerEvent.move == 4`.
- [ ] **Step 2:** `cargo test -p vbie-codegen -p vbie-format` → FAIL.
- [ ] **Step 3: Implement** the registry (Contracts) and codegen; run `cargo run -p vbie-codegen`; then `required_runtime` (skip skippable types and properties) and `format_version` in `model.rs`, used by both writers.
- [ ] **Step 4: Verify**
  - Rust gate → PASS. `fixtures_are_canonical` and `binary_draws_like_json` pass, and `git status --porcelain fixtures` is empty (every fixture still says 1.0).
  - `for f in ../fixtures/*.vbie.json ../fixtures/*.vbie; do cargo run -q -p vbie-cli -- validate "$f"; done` → all `ok`.
  - `pnpm --filter @vbie/web test`; `cd runtimes/flutter && fvm flutter test test/schema_test.dart` → PASS.
- [ ] **Step 5: Commit** `feat(format): add the skippable interaction group to the registry` (+ Co-Authored-By line).

---

### Task 2: State machine model, lookup, inputs and budgets

**Files:**
- Create: `core/crates/vbie-runtime/src/{model/state_machine.rs, build/state_machine.rs, state_machine/mod.rs}`, `core/crates/vbie-runtime/tests/{common/mod.rs, sm_model.rs}`
- Modify: `core/crates/vbie-runtime/src/{build/mod.rs, build/anim.rs, model/artboard.rs, model/mod.rs, file.rs, error.rs, instance.rs, lib.rs}`, `core/crates/vbie-runtime/tests/instance.rs` (replace `state_machine_not_supported`), `core/crates/vbie-ffi/src/lib.rs` (`code_of` arm only, so the workspace builds)

**Interfaces:**
- Produces: the runtime model (Contracts), the Call 5 resolution and artboard ownership, `RuntimeError::StateMachineNotFound`, `Instance::{set_bool, set_number, fire_trigger, get_bool, get_number, inputs}` (Call 4), the `Event`/`InputInfo`/`InputValue` types, the budget constants, and the test helper (Contracts).
- `state_machine/mod.rs` holds `pub(crate) struct StateMachineRun` (index of the def, input values, trigger flags; T3–T6 extend it). `Instance` gains `sm: Option<StateMachineRun>`.
- `build/state_machine.rs`: `pub(crate) fn add_state_machines(objs: &[Object], boards: &mut [ArtboardDef], events: &HashMap<u32, usize>)`, run after `add_animations`; `build/anim.rs` fills `AnimationDef.events`; `File::events` is filled in `File::from_document`.
- In T2 an instance with a state machine draws the base pose; the engine comes in T3.

- [ ] **Step 1: Write failing tests**
  - `build/state_machine.rs` unit tests (`#[cfg(test)]`, built from `common`-style JSON):
    - `builds_layers_states_and_transitions`: BASIC + transition 120 → one def `SM`, inputs `[go Bool(false), level Number(0), fire Trigger]`, one layer with `entry Some(0)`, `any Some(1)`, 6 states, and state 0's transition targeting the state index of 114.
    - `invalid_references_disable_items` (Call 5):
      - a BoolCondition on `level` → `Never`;
      - a transition `targetId` 2 (a Shape) → `target None`;
      - a Listener `targetId` 116 → `nodes` empty;
      - a ListenerBoolChange on `fire` → dropped;
      - a layer without EntryState → `entry None`;
      - blend animations with values `[1, 0, 0]` (file order) → sorted `[(0, a), (0, b), (1, c)]`, ties in file order.
    - `listener_nodes_include_descendants`: a Group 40 with Shape 41 → a listener on 40 has `nodes == [40, 41]`.
    - `event_keys_sort_by_time`: EventKeys at 0.75, 0.25, 0.25 → `events` times `[0.25, 0.25, 0.75]`, ties in file order.
  - `tests/sm_model.rs`:
    - `state_machine_lookup`: `Instance::new(file, None, Some("Nope"))` → `Err(StateMachineNotFound("Nope"))`, Display `state machine "Nope" not found`; `Some("SM")` → Ok.
    - `state_machine_belongs_to_the_artboard_of_its_animations`: a second Artboard 60 `B` with Shape 61 and Animation 62 keying 61's x; a machine `SMB` whose only AnimationState plays 62 → `Instance::new(f, Some("B"), Some("SMB"))` is Ok; `(f, None, Some("SMB"))` → `StateMachineNotFound`.
    - `inputs_by_name`:
      - `set_bool("nope", true) == false`; `set_bool("level", true) == false`; `set_number("level", f32::NAN) == false`;
      - `set_number("level", 0.7) == true` and `get_number("level") == Some(0.7)`;
      - `get_bool("go") == Some(false)`, `get_bool("level") == None`, `fire_trigger("go") == false`, `fire_trigger("fire") == true`;
      - `inputs()` == `[go Bool(false), level Number(0.7), fire Trigger]`;
      - with a second BoolInput `go` (id 121, boolValue true) after 101, `get_bool("go") == Some(false)` (first wins).
    - `no_state_machine_instance_has_no_inputs`: `new(f, None, None)` → `set_bool("go", true) == false`, `inputs()` empty.
    - `budgets_are_enforced`: a layer with 1022 extra AnimationStates (1028 states in all) → `Err(NotSupported("state machine with more than 1024 states"))`; 257 Listeners → `Err(NotSupported("state machine with more than 256 listeners"))`.
- [ ] **Step 2:** `cargo test -p vbie-runtime` → FAIL.
- [ ] **Step 3: Implement** per Interfaces and Calls 4–5.
- [ ] **Step 4: Verify** Rust gate → PASS; goldens untouched.
- [ ] **Step 5: Commit** `feat(runtime): build state machines from the file and expose inputs by name` (+ Co-Authored-By line).

---

### Task 3: Engine — layers, transitions, conditions, exit time, triggers

**Files:**
- Create: `core/crates/vbie-runtime/src/state_machine/layer.rs`, `core/crates/vbie-runtime/tests/sm_engine.rs`
- Modify: `core/crates/vbie-runtime/src/{state_machine/mod.rs, instance.rs}`

**Interfaces:**
- Consumes: T2 model and `StateMachineRun`.
- Produces: `pub(crate) struct StateRun { players: Vec<(usize /* animation */, AnimationPlayer)>, elapsed: f32, fresh: bool }` (one per active state; T4 adds the mix source, T5 reads `fresh`), and `StateMachineRun::advance(&mut self, def: &StateMachineDef, board: &ArtboardDef, dt: f32, floats: &mut [f32], colors: &mut [u32])`, the Call 3 steps 2–4 for instantaneous transitions (a `duration > 0` switches at once until T4), and Call 3's `Instance::new` / `advance` behaviour. Step 1 is an empty hook until T6. The non-state-machine path of `advance` is untouched.

- [ ] **Step 1: Write failing tests** (`tests/sm_engine.rs`; float checks within 1e-3)
  - `entry_enters_the_first_state_at_new`: `sm("")` → `x == 10`, `color == 0xFFFF0000`.
  - `bool_condition_switches_states`: + 121 (114 → 115, BoolCondition 122 `go` equal) and 123 (115 → 114, BoolCondition 124 `go` notEqual). `advance(0.1)` → x 10; `set_bool go true`, `advance(0.1)` → x 90; `set_bool go false`, `advance(0.1)` → x 10.
  - `number_conditions_compare_with_each_op`: 114 → 115 with NumberCondition(`level`, op, 0.5); a fresh instance per row, `set_number level`, `advance(0.1)`; fires → x 90, else 10. Rows (op, level, fires): (equal, 0.5, T), (equal, 0.4, F), (notEqual, 0.4, T), (less, 0.4, T), (less, 0.5, F), (lessOrEqual, 0.5, T), (greater, 0.6, T), (greater, 0.5, F), (greaterOrEqual, 0.5, T).
  - `bool_condition_other_ops_compare_with_one`: BoolCondition op `greaterOrEqual` holds only when `go` is true; op `less` only when false.
  - `triggers_last_one_advance`:
    - AnyState 112 → 116 with TriggerCondition `fire`: `fire_trigger`, `advance(0.25)` → x 25.
    - A fresh machine with 114 → 115 requiring TriggerCondition `fire` **and** BoolCondition `go` equal: `fire_trigger`, `advance(0.1)` → x 10; `set_bool go true`, `advance(0.1)` → x 10 (trigger cleared).
  - `any_state_transitions_win_and_skip_self`:
    - Any → 116 (`go`) and 114 → 115 (`go`): `set_bool go true`, `advance(0.25)` → x 25 (Any first).
    - Then `advance(0.25)` → 50 and `advance(0.25)` → 75 (Any → current is skipped, so Sweep never restarts).
  - `one_transition_per_layer_per_advance`: unconditional 114 → 115 and 115 → 114 → x after each of three `advance(0.1)`: 90, 10, 90.
  - `exit_time_gates_transitions`:
    - `sm_entry(116, …)` with 116 → 114, `exitTime 0.5`, no conditions: `advance(0.25)` → 25; `advance(0.25)` → 50; `advance(0.25)` → 10.
    - With `exitTime 1.5`: still Sweep after 6 × `advance(0.25)` (x 50), Left after the 7th.
  - `exit_state_stops_the_layer`: 114 → 113 (`go`): `set_bool go true`, `advance(0.1)` returns false; x stays 10. After a further `set_bool go false`, `advance(0.1)` is still false.
  - `layers_apply_in_file_order`: + layer 130 (Entry 131 → AnimationState 132 playing Right, transition 133) → `x == 90`, `color == 0xFF0000FF`.
  - `advance_reports_changes`: `advance(0.1)` on Left is false. With 114 → 115 (`go`): `set_bool go true`, `advance(0.1)` is true. With 115 → 114 (`go` notEqual): `set_bool go false`, `advance(f32::NAN)` is true and x 10; `advance(-1.0)` is false.
  - `cyclic_and_invalid_graphs_stay_bounded` (Review Focus 1):
    - unconditional 114 → 115 → 116 → 114 and Any → 114: 1000 × `advance(0.016)` finish, and x stays finite;
    - a condition on an input of another machine never fires;
    - a transition to a Shape never fires;
    - an AnimationState playing an animation of artboard B leaves x at its previous value.
- [ ] **Step 2:** `cargo test -p vbie-runtime --test sm_engine` → FAIL.
- [ ] **Step 3: Implement** per Interfaces and Call 3.
- [ ] **Step 4: Verify** Rust gate → PASS.
- [ ] **Step 5: Commit** `feat(runtime): run state machine layers, transitions and conditions` (+ Co-Authored-By line).

---

### Task 4: Mixing, interruptible transitions, state speed and BlendState1D

**Files:**
- Create: `core/crates/vbie-runtime/src/state_machine/pose.rs`, `core/crates/vbie-runtime/tests/sm_mix.rs`
- Modify: `core/crates/vbie-runtime/src/{state_machine/layer.rs, path_cache.rs, instance.rs}`

**Interfaces:**
- Consumes: T3 layer runtime; `KeyedProperty::sample`, `lerp_color`, `Interpolator`.
- Produces:
  - `pose.rs`: `pub(crate) fn sample_state(state: &StateDef, run: &StateRun, board: &ArtboardDef, inputs: &[InputValue], floats: &[f32], colors: &[u32]) -> Vec<(Target, KeyValue)>` (AnimationState samples; BlendState1D per Call 6);
  - `pub(crate) fn apply(samples: &[(Target, KeyValue)], weight: f32, floats: &mut [f32], colors: &mut [u32])` (weight 1 = assignment; a non-finite float result keeps the old value);
  - mixing with `duration`, `interp` and `interruptible`; the AnimationState `speed`.
- `PathCache::new` takes `props: impl IntoIterator<Item = &'a KeyedProperty>`; the state-machine instance passes every animation of the artboard (Call 6).

- [ ] **Step 1: Write failing tests** (`tests/sm_mix.rs`; floats within 1e-3)
  - `transition_mix_is_linear_by_default`: 114 → 115 (`go`) `duration 0.5`. `set_bool go true`:
    - `advance(0.25)` → x 50, `color == 0xFF800080`;
    - `advance(0.25)` → x 90, `0xFF0000FF`;
    - `advance(0.25)` → x 90.
  - `mix_uses_the_transition_interpolator`: the same plus HoldInterpolator 140 as `interp` → `advance(0.25)` → x 10; `advance(0.25)` → x 90.
  - `non_interruptible_mix_blocks_transitions`: 114 → 115 (`go`) duration 0.5; 115 → 116 (`go` notEqual) duration 0.
    - `set_bool go true`, `advance(0.25)` → 50; `set_bool go false`, `advance(0.1)` → 66; `advance(0.15)` → 90; `advance(0.1)` → 10 (Sweep at 0.1).
    - Same graph with `interruptible true`: after `set_bool go false`, `advance(0.1)` → 10.
  - `state_speed_scales_playback`: `sm_entry(116, …)` with AnimationState 116 at `speed 2` → `advance(0.25)` → 50. `speed 0` → 0; `speed -1` → 0.
  - `blend_1d_weights_by_input`: BlendState1D 150 (`inputId` 102) with BlendAnimation 151 (Left, value 0) and 152 (Right, value 1); `sm_entry(150, …)`.
    - `set_number level 0.25`, `advance(0.1)` → x 30, `color == 0xFFBF0040`.
    - level −1 → 10; level 2 → 90; level 1 → 90.
    - The same with 152 listed before 151 → the same results.
    - Blend input pointing at BoolInput 101 → reads 0 → x 10.
  - `mixing_into_a_blend_state`: 114 → 150 (`go`) duration 0.5; `set_number level 1`, `set_bool go true`, `advance(0.25)` → x 50.
- [ ] **Step 2:** `cargo test -p vbie-runtime --test sm_mix` → FAIL.
- [ ] **Step 3: Implement** per Interfaces and Call 6.
- [ ] **Step 4: Verify** Rust gate → PASS; P1 goldens untouched (the `PathCache::new` change is signature-only for the animation path).
- [ ] **Step 5: Commit** `feat(runtime): cross-fade transitions and blend 1D states` (+ Co-Authored-By line).

---

### Task 5: Events — EventKey crossing, StateEvents and the drain

**Files:**
- Create: `core/crates/vbie-runtime/src/state_machine/events.rs`, `core/crates/vbie-runtime/tests/sm_events.rs`
- Modify: `core/crates/vbie-runtime/src/{animation/player.rs, state_machine/layer.rs, state_machine/mod.rs, instance.rs, lib.rs}`

**Interfaces:**
- Consumes: `AnimationDef.events`, `StateDef.events`, `File.events` (T2).
- Produces: `AnimationPlayer::advance_crossing`, `Instance::drain_events`, `events_json`, `inputs_json`, `MAX_EVENTS` (Contracts; Call 7). `StateMachineRun::advance` gains `events: &mut Vec<Event>` (and `file_events: &[EventDef]`). The instance keeps `events: Vec<Event>`; the non-state-machine path tracks `fresh` (true from `new`/`seek`/`reset` until the first advance that moves the playhead).

- [ ] **Step 1: Write failing tests**
  - `player.rs` unit tests, keys `[0.25, 0.75]`, `d = 1`:
    - `crossing_forward_and_loop_wrap` (loop, not fresh):
      - from 0, `dt 0.5` → `[0]`; `dt 0.5` → `[1]`; `dt 0.5` → `[0]`;
      - from 0.5, `dt 1.5` → `[1, 0]`.
    - `crossing_ping_pong_backward` (pingPong): `dt 0.5` → `[0]`; `dt 1.0` → `[1]`; `dt 0.5` → `[0]`.
    - `crossing_one_shot_end`: keys `[1.0]`; `dt 2` → `[0]`; `dt 1` → `[]`.
    - `fresh_start_includes_zero`: keys `[0.0]`, fresh; `dt 0.1` → `[0]`, then not fresh, `dt 0.1` → `[]`.
    - `huge_dt_fires_each_key_once` (Review Focus 2): loop from 0.5, `dt 1e9` → `[1, 0]` and `time()` finite in `[0, 1]`. pingPong the same: each key once, time finite. `dt NaN` → `[]`, returns false.
  - `tests/sm_events.rs` (SCENE + BASIC, plus Event 200 `a` payload `""`, Event 201 `b` payload `p"q`):
    - `event_keys_fire_on_a_state_machine`: EventKeys on Sweep (202: `a` at 0.25; 203: `b` at 0.75); `sm_entry(116, …)`. `drain` after `new` → `[]`; `advance(0.5)` → `[a]`; `advance(0.5)` → `[b]`; `advance(0.5)` → `[a]`; `advance(1.5)` → `[b, a]`.
    - `state_events_fire_on_enter_and_exit`: StateEvent 205 on 114 (`a`, enter) and 206 on 114 (`b`, exit), plus 114 → 115 (`go`). `drain` after `new` → `[a]`; `set_bool go true`, `advance(0.1)` → `[b]`.
    - `transition_events_come_before_event_keys`: `sm(…)`; 114 → 116 (`go`); StateEvent on 116 (`b`, enter); EventKey on Sweep `a` at 0. `set_bool go true`, `advance(0.1)` → `[b, a]`.
    - `mix_sources_fire_no_events`: `sm_entry(116, …)`; 116 → 114 (`go`) duration 1; EventKey `b` on Sweep at 0.75. `advance(0.5)`, `set_bool go true`, `advance(0.5)` → `[]`.
    - `first_animation_fires_without_a_state_machine`: EventKey `a` on Left at 0.5; `new(f, None, None)`, `advance(0.6)` → `[a]`; `advance(0.6)` → `[]`.
    - `events_are_capped`: a loop animation (1 s) with 100 EventKeys at `i/100` as the first animation; `advance(0.995)` → `drain().len() == 64`, names in time order (keys 0..63); `drain()` → `[]`.
  - `events.rs` unit tests:
    - `events_json_escapes`: `[Event { name: "a", payload: "p\"q\\\n\u{1}é" }]` → `r#"[{"name":"a","payload":"p\"q\\\n\u0001é"}]"#`; `[]` → `"[]"`.
    - `inputs_json_shapes`: `[go Bool(true), level Number(0.5), fire Trigger]` → `[{"name":"go","type":"bool","value":true},{"name":"level","type":"number","value":0.5},{"name":"fire","type":"trigger"}]`.
- [ ] **Step 2:** `cargo test -p vbie-runtime --test sm_events` and `cargo test -p vbie-runtime --lib` → FAIL.
- [ ] **Step 3: Implement** per Interfaces and Call 7.
- [ ] **Step 4: Verify** Rust gate → PASS; goldens untouched.
- [ ] **Step 5: Commit** `feat(runtime): fire event keys and state events and drain them as JSON` (+ Co-Authored-By line).

---

### Task 6: Shared hit testing, listeners, pointer input and reset

**Files:**
- Move (`git mv`): `core/crates/vbie-editor-core/src/geom.rs` → `core/crates/vbie-runtime/src/hit.rs`; `core/crates/vbie-editor-core/src/geom_tests.rs` → `core/crates/vbie-runtime/src/hit_tests.rs`
- Create: `core/crates/vbie-runtime/src/state_machine/listener.rs`, `core/crates/vbie-runtime/tests/sm_pointer.rs`
- Modify: `core/crates/vbie-runtime/src/{lib.rs, instance.rs, state_machine/mod.rs}`, `core/crates/vbie-editor-core/src/{lib.rs, measure.rs, inspect.rs}`, `core/AGENTS.md` (layer 3 lists hit testing and the state machine; layer 6 lists `vbie_runtime::hit` instead of its own geometry)

**Interfaces:**
- Consumes: `Instance::nodes`, `fit_matrix`, `Mat2D::invert`, T2 `ListenerDef`/`ActionDef`, T5 event queue.
- Produces: `vbie_runtime::hit` (Contracts; the moved functions become `pub`), `hit::node_hit`, and `NodeView.fill = Some(FillRule::NonZero)` for Images (Call 8). `editor-core measure::hit` becomes `nodes.iter().rev().find(|n| node_hit(n, p, tolerance))` and keeps returning `chain(doc, id)`.
- `Instance::pointer`, `Instance::reset`, `MAX_POINTER_EVENTS`, listener processing as step 1 of Call 3 (Call 9). `draw` stores the inverse fit matrix when the fit succeeds.

- [ ] **Step 1: Write failing tests**
  - The moved `hit_tests.rs` pass unchanged (only `use` paths change). New: `node_hit_matches_the_editor_rule`: a 40×40 rect node at identity, stroke 10 and no fill → `(0, 0)` misses, `(22, 0)` hits, `(26, 0)` misses; with fill NonZero, `(0, 0)` hits.
  - editor-core's existing `hitTest` query tests pass unchanged.
  - `tests/sm_pointer.rs`. Base = `sm_entry(0, …)` (the layer stays at Entry, so Box keeps x 50 and covers `[30, 70]²`). Draw at `Viewport { 200, 200, Contain }` (scale 2) unless stated.
    - `pointer_needs_a_drawn_view`: before any draw, `pointer(Move, 100, 100) == false`; after a draw, true. `pointer(Move, f32::NAN, 0)` false. A `new(f, None, None)` instance → false.
    - `enter_and_exit_set_inputs`: Listener 300 (target 2, enter; ListenerBoolChange 301 `go` setTrue) and Listener 302 (target 2, exit; 303 `go` setFalse).
      - `Move (100, 100)`, `advance(0)` → `get_bool go == Some(true)`;
      - `Move (20, 20)`, `advance(0)` → `Some(false)`.
    - `enter_fires_once_while_inside`: enter → ListenerBoolChange `go` toggle; `Move (100, 100)`, `advance(0)`, `Move (110, 100)`, `advance(0)` → `go` true.
    - `down_up_and_actions`: Listener 304 (down; ListenerTriggerChange 305 `fire`, ListenerFireEvent 306 → Event 200 `a`); Listener 307 (up; ListenerNumberChange 308 `level` 7); Any → 116 on `fire`.
      - `Down (100, 100)`, `Up (100, 100)`, `advance(0.25)` → x 25, `drain == [a]`, `get_number level == Some(7)` (both hit the pose before Sweep moves Box);
      - then `Down (20, 20)`, `advance(0)` → `drain == []`.
    - `leave_exits_every_listener`: as `enter_and_exit_set_inputs`; inside `Move`, `advance(0)`, then `pointer(Leave, 0, 0)`, `advance(0)` → `go` false.
    - `fit_is_inverted`:
      - `Viewport { 400, 200, Contain }`: `Move (200, 100)` hits, `Move (100, 100)` misses;
      - `Viewport { 200, 100, Fill }`: `Move (100, 50)` hits.
    - `group_targets_hit_through_descendants`: Group 40 (parent 1), Shape 41 (parent 40, x 20 y 20), Rect 42 10×10, Fill 43; listener on 40, enter → `go` setTrue. `Move (40, 40)` → `go` true.
    - `stroke_counts_for_hits`: Shape 50 (x 50 y 50) with Rect 51 40×40 and Stroke 52 thickness 10, no Fill; listener on 50, enter → `go` setTrue. `Move (100, 100)` → false; `Move (144, 100)` (artboard 72, 50) → true.
    - `pointer_queue_is_bounded_and_moves_coalesce`: 100 × `Move` all return true; then 40 alternating `Down`/`Up` → exactly 31 return true; after `advance(0)` the queue accepts again.
    - `reset_restores_the_initial_state`: `sm(…)` with 114 → 115 (`go`), and a StateEvent on 114 (`a`, enter):
      - `set_bool go true`, `advance(0.1)` (x 90), `drain`; then `reset()` → x 10, `get_bool go == Some(false)`, `drain == [a]`.
      - On `new(f, None, None)` of a file whose first animation is Sweep: `advance(0.5)`, `reset()` → x 0.
    - `listener_on_a_state_is_inert`: Listener with `targetId` 114 → `Move` anywhere then `advance(0)` changes nothing and does not panic.
- [ ] **Step 2:** `cargo test -p vbie-runtime -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** the move first (`git mv`, then fix paths and visibility), then `node_hit`, `NodeView.fill`, listeners, pointer and reset, per Calls 8–9.
- [ ] **Step 4: Verify**
  - Rust gate → PASS.
  - `git diff -M --stat HEAD` shows `geom.rs => hit.rs` and `geom_tests.rs => hit_tests.rs` as renames.
  - `cargo tree -i vbie-editor-core --workspace -e normal` per Global Constraints.
  - `scripts/build-editor-wasm.sh && pnpm --filter @vbie/editor test` → PASS.
- [ ] **Step 5: Commit** `feat(runtime): hit-test pointer listeners in the core, shared with the editor` (+ Co-Authored-By line).

---

### Task 7: The button fixture, the Rust scenario runner and forward compatibility

**Files:**
- Create: `core/crates/vbie-editor-core/tests/{button.rs, button.commands.json}`, `fixtures/{button.vbie.json, button.vbie, scenarios/button.json}`, `fixtures/golden/button/*`, `fixtures/golden-img/button/*`, `fixtures/golden-scenario/button/*` (generated), `core/crates/vbie-runtime/tests/scenario.rs`, `scripts/check-forward-compat.sh`
- Modify:
  - `core/crates/vbie-runtime/Cargo.toml` (`[dev-dependencies] serde_json.workspace = true`)
  - `core/crates/vbie-runtime/tests/golden.rs` (`FIXTURES` += `"button"`) and `tests/forward_compat.rs`
  - `core/crates/vbie-raster/tests/golden_img.rs` (`SIZES` += `("button", 200, 200)`; scenario images)
  - `runtimes/web/test/decode.test.ts` (88 → 96), `runtimes/web/test/conformance.test.ts` (44 → 48)
  - `.github/workflows/ci.yml` (rust job: `../scripts/check-forward-compat.sh`)
  - `fixtures/README.md` (button row; "Scenarios" section with the schema, runner protocol and rewrite commands; image count 12 dirs × 4 = 48)

**Interfaces:**
- Consumes: editor-core `create` (nested, root types allowed), `addShape`, `addPath`, `addAnimation`, `setKeyframe`, `setInterpolation` (P2); the whole engine (T2–T6).
- The script follows P2c Call 16: an array of `{ "commands": [...], "created": [...] }` batches; ids hardcoded from `created`; the test asserts each batch's `created`, writes `fixtures/button.vbie.json` (`write_json`) and `button.vbie` (`export_binary`) under `VBIE_UPDATE_GOLDEN=1` and otherwise compares bytes; undoing every batch restores `Editor::new()`. Create states before the transitions that reference them, one batch per layer of references.
- **Button content** (artboard `Button`, 200 × 200):
  - **Body**: Shape at (100, 100), Rect 140 × 56, `cornerRadius 28`, Fill SolidColor `#FF3B5BDB`.
  - **Check**: Shape at (100, 100), `opacity 0`; open PointsPath (−14, 0), (−4, 10), (14, −10); Stroke `#FFFFFFFF` thickness 6, cap and join round; TrimPath `end 0`.
  - Animations, oneShot, all keys at time 0 unless stated (first = Idle, so old runtimes show idle):

    | animation | duration | Body.scaleX/scaleY | Body color | Check.opacity | other |
    |---|---|---|---|---|---|
    | Idle | 0.1 | 1 | `#FF3B5BDB` | 0 | |
    | Hover | 0.1 | 1.05 | `#FF5C7CFA` | 0 | |
    | Pressed | 0.1 | 0.95 | `#FF2B44B0` | 0 | |
    | Success | 0.5 | 1 | `#FF2FB344` | 1 | Check TrimPath.end 0 → 1 at 0.3, cubic 0.42 0 0.58 1; EventKey `success` at 0.4 |
  - Events: `press` (payload `""`), `success` (payload `"done"`).
  - StateMachine `Button`: inputs BoolInput `hover`, BoolInput `pressed`, TriggerInput `success`. Layer `Main` with Entry, Any, Idle, Hover, Pressed (StateEvent enter → `press`), Success.
  - Transitions (all `interruptible true` except Any → Success; "cubic" is CubicInterpolator 0.25 0.1 0.25 1):

    | from → to | conditions | duration | interp |
    |---|---|---|---|
    | Entry → Idle | — | 0 | |
    | Idle → Hover | hover equal | 0.1 | cubic |
    | Hover → Idle | hover notEqual | 0.1 | cubic |
    | Hover → Pressed | pressed equal | 0.05 | |
    | Pressed → Hover | pressed notEqual, hover equal | 0.1 | |
    | Pressed → Idle | hover notEqual | 0.1 | |
    | Any → Success | trigger success | 0.15 | (not interruptible) |
    | Success → Idle | — (`exitTime 1`) | 0.2 | |
  - Listeners on Body: enter → hover setTrue; exit → hover setFalse and pressed setFalse; down → pressed setTrue; up → pressed setFalse.
- **Scenario** `fixtures/scenarios/button.json`: view 200 × 200 contain, `initialEvents []`, steps:
  1. move (20, 20), advance 0.1, events `[]`
  2. move (100, 100), advance 0.05, `[]`
  3. advance 0.1, `[]`
  4. down (100, 100), advance 0.1, `[press]`
  5. up (100, 100), advance 0.1, `[]`
  6. fireTrigger `success`, advance 0.2, `[]`
  7. advance 0.25, `[success "done"]`
  8. leave, advance 0.2, `[]`
  9. advance 0.3, `[]`
- `tests/scenario.rs`: `pub`-free helpers parse a scenario with `serde_json::Value` and run Call 12's protocol; `VBIE_UPDATE_GOLDEN=1` writes `golden-scenario/<name>/NN.{bin,txt}`, otherwise compares. `golden_img.rs` gains `scenario_images_match_goldens`: every `golden-scenario/<name>/NN.bin` rendered at `SCENARIO_SIZES = &[("button", 200, 200)]` equals `NN.png` (written under update), and the set of scenario dirs equals the table.
- `scripts/check-forward-compat.sh [rev=573fa0f]`: `git archive <rev> core rust-toolchain.toml spec | tar -x -C <tmp>`; build that `vbie-cli` (release, its own target dir); for `fixtures/button.vbie` and `button.vbie.json`, the old `validate` exits 0, and the old `dump <file> --time t --size 200x200` equals today's for t in 0, 0.25, 0.5, 1. Prints `ok: button plays its first animation on <rev>`; exits non-zero on any difference. Removes `<tmp>` on exit.

- [ ] **Step 1: Write failing tests**
  - `button.rs`:
    - `script_builds_the_button_fixture`: every batch's `created` holds; the fixture bytes equal; `validate` accepts the document; undo returns `Editor::new()`; the header bytes `[4..12]` of `button.vbie` are `[1,0,1,0,1,0,0,0]`.
    - `editor_queries_survive_interaction_objects`: `animations` lists 4 animations named `Idle`, `Hover`, `Pressed`, `Success`, each without EventKey entries; `summary` succeeds.
  - `scenario.rs` `scenarios_match_goldens`: the protocol passes for `button` (10 frames, events per step as listed).
  - `forward_compat.rs`:
    - `interaction_objects_do_not_change_the_first_animation`: `button.vbie.json`, read, with every object whose type key is in 400..=499 removed and rewritten, draws the same `t`-frames (debug text at 0, 0.25, 0.5, 1 with no state machine) as the full file.
    - `button_header_keeps_min_runtime_1_0`.
  - The golden suites include `button`. `has_44_cases…` becomes `has_48_cases_and_valid_override_keys`, and the decode count is 96.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test button` → FAIL (no fixture).
- [ ] **Step 3: Implement**, then generate in this order (in `core/`):
  1. `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-editor-core --test button`
  2. `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`
  3. `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test scenario`
  4. `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img`

  Inspect the PNGs by eye: `golden-img/button/t*` show the blue pill; scenario `02` is between blue and light blue; `03` is light blue and larger; `04` is dark and smaller; `06` and `07` are green with the check partly / fully drawn; `09` is blue again. `git diff --stat fixtures/golden fixtures/golden-img` lists only added `button/` paths.
- [ ] **Step 4: Verify**
  - Rust gate → PASS.
  - `cargo run -p vbie-cli -- validate ../fixtures/button.vbie` → `ok`.
  - `scripts/check-forward-compat.sh` → `ok: …`.
  - `pnpm --filter @vbie/web test` → PASS. If the Web or Flutter image conformance for `button` goes beyond the default tolerance on anti-aliased edges only, add an `overrides.json` entry and a README line with the measured permille, as for `loading-success`.
  - `cd runtimes/flutter && VBIE_FFI_LIB=… fvm flutter test` → PASS.
- [ ] **Step 5: Commit** `test: build the button fixture with core commands, add its scenario and goldens` (+ Co-Authored-By line).

---

### Task 8: C ABI and WASM bindings

**Files:**
- Modify: `core/crates/vbie-ffi/{src/lib.rs, tests/abi.rs}`, `core/crates/vbie-ffi/include/vbie.h` (regenerated: `(cd core/crates/vbie-ffi && cbindgen --config cbindgen.toml --output include/vbie.h)`), `runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/vbie_flutter.c`, `core/crates/vbie-wasm/src/lib.rs`, `runtimes/web/test/wasm.test.ts`

**Interfaces:**
- Consumes: the T2–T6 `Instance` API, `events_json`, `inputs_json`, `PointerKind::from_u32`.
- Produces: the C ABI and the WASM API (Contracts). Every new `extern "C"` follows the crate's pattern: null checks, `catch_unwind(AssertUnwindSafe(..))`, `false` / `EMPTY` on panic, `// SAFETY:` per `unsafe` block. Names go through one helper `unsafe fn name_arg<'a>(p: *const c_char) -> Option<&'a str>`. `VbieBuffer`'s doc says its lifetime is stated per function.

- [ ] **Step 1: Write failing tests**
  - `abi.rs` (button fixture):
    - `inputs_round_trip_through_the_c_abi`:
      - `vbie_set_bool(inst, c"hover", true)` → true; `vbie_get_bool` → true with `out == true`;
      - `c"nope"` → false; a null name → false; a name with bytes `[0xff, 0]` → false;
      - `vbie_fire_trigger(c"success")` → true;
      - `vbie_inputs` → `[{"name":"hover","type":"bool","value":true},{"name":"pressed","type":"bool","value":false},{"name":"success","type":"trigger"}]`;
      - `vbie_get_number(c"hover")` → false.
    - `events_drain_as_json`: hover move then down at (100, 100) after a 200 × 200 draw, `vbie_advance(0.1)` twice → `vbie_events` contains `{"name":"press","payload":""}`; the next call → `[]`.
    - `pointer_kinds_and_reset`: after a draw, `vbie_pointer(inst, 2, 100, 100)` → true and `(inst, 9, 0, 0)` → false; `vbie_advance(0)` → `hover` true; `vbie_reset` → `hover` false.
    - `null_instance_is_safe`: every new function with a null `inst` returns false / an empty buffer / nothing.
    - `unknown_state_machine_sets_not_found`: `vbie_instance_new(file, null, c"Nope", &err)` → null, `err == 3`; `vbie_error_message(3)` reads `artboard or state machine not found`.
  - `vbie-wasm` unit test `state_machine_api`: on the button, `set_bool("hover", true)`, `get_bool("hover") == Some(true)`, `inputs()` as above, `pointer(2, 100.0, 100.0)` false before a draw and true after, `events()` drains, `reset()` clears `hover`.
  - `wasm.test.ts` `state_machine_methods_round_trip` (skipped when the WASM is not built): the same through the JS bindings; `get_number('nope') === undefined`.
- [ ] **Step 2:** `cargo test -p vbie-ffi -p vbie-wasm` → FAIL.
- [ ] **Step 3: Implement**; regenerate `vbie.h`; add the nine names to both lists in `vbie_flutter.c`.
- [ ] **Step 4: Verify**
  - Rust gate → PASS.
  - The header check per CI: regenerate, then `git diff --exit-code` is clean after the commit.
  - `scripts/check-ffi-keepalive.sh` → `ok: 17 functions kept alive`.
  - `scripts/build-wasm.sh && pnpm --filter @vbie/web test` → PASS.
- [ ] **Step 5: Commit** `feat(ffi,wasm): expose inputs, pointer, events and reset` (+ Co-Authored-By line).

---

### Task 9: `@vbie/web` — inputs, pointer forwarding, events, reset

**Files:**
- Create: `runtimes/web/src/api/pointer.ts`, `runtimes/web/test/pointer.test.ts`
- Modify: `runtimes/web/src/{api/player.ts, index.ts}`, `runtimes/web/test/player.test.ts` (fakes gain the T8 methods and canvas `addEventListener`/`removeEventListener`), `runtimes/web/AGENTS.md` (the public API line, pointer space, event drain)

**Interfaces:**
- Consumes: the T8 WASM API.
- Produces: the `@vbie/web` API (Contracts; Calls 9–10).
- `create` attaches `pointerdown`, `pointerup`, `pointermove`, `pointerleave`, `pointercancel` to the canvas; `destroy` removes them. Each event becomes `pointerKinds(e.type, e.pointerType)`, each sent as `instance.pointer(POINTER_KIND[k], e.offsetX * canvas.width / cssWidth, e.offsetY * canvas.height / cssHeight)`. Nothing is sent while the size is 0.
- `tick`: `advance(dt)`, render, then `events()`. When the string is not `[]`, parse it and call each listener in order. A throwing listener is rethrown with `queueMicrotask`, and the others still run. Delivery stops once `destroyed`.
- `setBool`/`setNumber`/`fireTrigger` call the instance. A `false` result warns `vbie: unknown input "<name>"` once per name and player (`console.warn`). `reset` calls the instance and marks the frame dirty (a paused player renders at once).

- [ ] **Step 1: Write failing tests**
  - `pointer.test.ts` `pointer_kinds_map_dom_events`: `('pointerdown','mouse')` → `['down']`; `('pointermove','pen')` → `['move']`; `('pointerup','mouse')` → `['up']`; `('pointerup','touch')` → `['up','leave']`; `('pointerleave','mouse')` and `('pointercancel','touch')` → `['leave']`; `('click','mouse')` → `[]`.
  - `player.test.ts`:
    - `forwards_dom_pointers_in_backing_store_pixels`: client size 100 × 50 with `devicePixelRatio` 2, after the first render, a `pointermove {offsetX 25, offsetY 10, pointerType 'mouse'}` → `pointer(2, 50, 20)`.
    - `touch_up_also_leaves` (Review Focus 3): `pointerup {pointerType 'touch'}` → `pointer(1, …)` then `pointer(3, …)`.
    - `destroy_removes_pointer_listeners`.
    - `drains_events_each_tick_in_order`: `events()` returns `'[{"name":"a","payload":""},{"name":"b","payload":"x"}]'` once → the listener gets `a` then `b`; an unsubscribed listener gets nothing; `events()` is called on every tick, with or without listeners.
    - `a_throwing_listener_does_not_starve_others`.
    - `destroy_inside_an_event_listener_stops_delivery` (Review Focus 5): the first listener calls `destroy()` → the second is not called; a later tick does not call `advance`.
    - `inputs_delegate_and_warn_once`: `setBool('hover', true)` → `set_bool('hover', true)`; `setBool('nope', true)` twice → one `console.warn`; `getNumber('x')` → whatever `get_number` returns; `inputs()` parses `inputs()` JSON.
    - `reset_redraws_a_paused_player`: paused, `reset()` → `instance.reset` called and one more `drawListView` call.
- [ ] **Step 2:** `pnpm --filter @vbie/web test` → FAIL.
- [ ] **Step 3: Implement** per Interfaces.
- [ ] **Step 4: Verify** `scripts/build-wasm.sh && pnpm --filter @vbie/web test && pnpm --filter @vbie/web exec tsc --noEmit && pnpm --filter @vbie/web lint` → PASS.
- [ ] **Step 5: Commit** `feat(web): add state machine inputs, pointer forwarding and events to the player` (+ Co-Authored-By line).

---

### Task 10: `@vbie/react` — `onEvent`, the ref handle and `useVbie`

**Files:**
- Create: `runtimes/react/src/useVbie.ts`, `runtimes/react/test/useVbie.test.tsx`
- Modify: `runtimes/react/src/{VbiePlayer.tsx, index.ts}`, `runtimes/react/test/VbiePlayer.test.tsx`, `runtimes/react/AGENTS.md`

**Interfaces:**
- Consumes: the T9 web API.
- Produces: `VbiePlayer` (forwardRef), `VbieHandle`, `VbiePlayerProps`, `useVbie` (Contracts). Re-exports `VbieEvent`, `VbieInput` from `@vbie/web`.
- `VbiePlayer` spreads the remaining canvas props onto `<canvas>`. It keeps `onEvent` in a ref, so changing it never recreates the player, and subscribes with `player.on('event', e => onEventRef.current?.(e))` after `create`.
- The handle (`useImperativeHandle`) delegates to the live web player. Before it exists, `play`/`pause`/`reset`/`setBool`/`setNumber`/`fireTrigger` are queued and replayed in order right after `create` resolves (Call 10). Getters return `undefined` and `inputs()` returns `[]`. A recreated player (src/artboard/stateMachine/fit change) starts with an empty queue.
- `useVbie()` returns a stable object: `ref = useRef<VbieHandle>(null)` plus methods that call `ref.current?.…`.

- [ ] **Step 1: Write failing tests** (`@vbie/web` mocked, as today)
  - `VbiePlayer.test.tsx`:
    - `on_event_prop_receives_player_events`: the mock's `on('event')` callback fires `{name:'a', payload:''}` → `onEvent` called with it.
    - `changing_on_event_keeps_the_player`: rerender with a new `onEvent` → `create` called once and the new handler gets the next event.
    - `canvas_props_pass_through`: `onClick` on `VbiePlayer` fires on canvas click; `aria-label` lands on the canvas.
  - `useVbie.test.tsx`:
    - `use_vbie_drives_the_player`: `vbie.fireTrigger('success')` and `vbie.setBool('hover', true)` reach the mock player after creation; `vbie.getBool('hover')` returns the mock's value.
    - `calls_before_load_are_queued` (Review Focus 4): `setBool('hover', true)` then `fireTrigger('go')` in a mount effect, while `create` is pending → after it resolves, the mock sees `setBool` then `fireTrigger`, in order.
    - `a_new_src_drops_the_queue`.
- [ ] **Step 2:** `pnpm --filter @vbie/react test` → FAIL.
- [ ] **Step 3: Implement** per Interfaces.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/react test && pnpm --filter @vbie/react exec tsc --noEmit && pnpm --filter @vbie/react lint && pnpm --filter web-gallery exec tsc --noEmit` → PASS.
- [ ] **Step 5: Commit** `feat(react): add onEvent, a player handle and useVbie` (+ Co-Authored-By line).

---

### Task 11: `vbie_flutter` — controller inputs, `Listener` pointers and `onEvent`

**Files:**
- Modify: `runtimes/flutter/lib/{vbie_flutter.dart, src/bridge/bindings.dart, src/bridge/native_instance.dart, src/api/vbie_controller.dart, src/api/vbie_view.dart}`, `runtimes/flutter/test/{native_instance_test.dart, vbie_view_test.dart}`, `runtimes/flutter/AGENTS.md`

**Interfaces:**
- Consumes: the T8 C ABI.
- Produces: the Dart API (Contracts; Calls 9–10).
- `bindings.dart`: one `lookupFunction` per new symbol (`isLeaf: true`). `NativeInstance` converts names with `toNativeUtf8` in an arena and decodes `VbieBuffer` with `utf8.decode` at once.
- `vbie_controller.dart` becomes `part of 'vbie_view.dart'`. The controller holds the attached `NativeInstance?` (set by `_VbieViewState` on load and cleared on dispose) and a list of pending calls, replayed in order on attach. Unknown names `debugPrint('vbie: unknown input "<name>"')` once per name, in `kDebugMode` only.
- `VbieView.build` wraps the `RepaintBoundary` in `MouseRegion(onExit: leave)` → `Listener(behavior: HitTestBehavior.opaque, onPointerDown, onPointerUp, onPointerMove, onPointerHover, onPointerCancel)`, passing `event.localPosition` (logical px, the size `drawList` gets). A non-mouse up sends up then leave.
- `_onTick`: `advance`, then `events()`, each passed to `widget.onEvent` in order. `controller.reset()` resets and repaints (`_frame.value++`).

- [ ] **Step 1: Write failing tests** (native tests skip without `VBIE_FFI_LIB`, as today)
  - `native_instance_test.dart` (button fixture):
    - `inputs round trip`: `setBool('hover', true)` → true, `getBool('hover')` → true, `setBool('nope', true)` → false, `getNumber('hover')` → null; `inputs()` → `[VbieBoolInput('hover', true), VbieBoolInput('pressed', false), VbieTriggerInput('success')]`.
    - `pointer and events`: `drawList(200, 200, contain)`, `pointer(move, 100, 100)` → true, `pointer(down, 100, 100)`, `advance(0.1)` twice → `events()` contains `VbieEvent('press', '')`; the next `events()` is empty.
    - `reset clears inputs`.
  - `vbie_view_test.dart` (button in a 200 × 200 `SizedBox`):
    - `hover and press reach the core and onEvent`: a mouse gesture moves to the center and pumps 16 ms frames → `controller.getBool('hover') == true`; then down/up → `onEvent` received `press`.
    - `a_touch_tap_ends_in_idle` (Review Focus 3): a touch tap at the center, then 0.5 s of frames → `getBool('hover') == false`.
    - `fireTrigger plays success and emits it`: `controller.fireTrigger('success')`, pump 0.7 s → `onEvent` received `VbieEvent('success', 'done')`.
    - `controller_calls_before_load_apply_after` (Review Focus 4): `controller.setBool('hover', true)` before `pumpWidget` → after load, `getBool('hover') == true`.
    - `unknown names never throw`: `controller.setBool('nope', true)` returns normally.
- [ ] **Step 2:** `(cd core && cargo build -p vbie-ffi --release) && cd runtimes/flutter && VBIE_FFI_LIB=$PWD/../../core/target/release/libvbie_ffi.dylib fvm flutter test` → FAIL.
- [ ] **Step 3: Implement** per Interfaces.
- [ ] **Step 4: Verify** the same `fvm flutter test` → PASS; `fvm dart analyze --fatal-infos`; `fvm dart format --set-exit-if-changed lib test`; `cd examples/flutter-gallery && fvm flutter test && fvm dart analyze --fatal-infos` → PASS.
- [ ] **Step 5: Commit** `feat(flutter): add controller inputs, pointer forwarding and onEvent` (+ Co-Authored-By line).

---

### Task 12: Scenario conformance on TS and Dart

**Files:**
- Create: `runtimes/web/test/scenario.test.ts`, `runtimes/flutter/test/scenario_test.dart`
- Modify: `runtimes/web/test/conformance.test.ts`, `runtimes/flutter/test/conformance_test.dart`

**Interfaces:**
- Consumes: the Call 12 protocol, the scenario schema (Contracts), the T7 goldens, the T8 WASM API (TS uses `WasmInstance` and `drawListView` directly), the T11 `NativeInstance`.
- Each runner discovers every `fixtures/scenarios/*.json`; for each frame it checks: live bytes equal `golden-scenario/<name>/NN.bin`, `debugDump` equals `NN.txt`, and the drained events equal the scenario's (parsed objects, in order). Pointer kinds map by name (`down` 0 … `leave` 3); fit `contain`/`cover`/`fill` → 0/1/2.
- The conformance suites refactor their `compare` helper to take a bin path, a png path and a tolerance key, and add one case per `golden-scenario/<name>/NN.png` with tolerance key `<name>`.

- [ ] **Step 1: Write failing tests**
  - `scenario.test.ts`, skipped when the WASM is not built: `scenario_matches_rust_goldens button` (10 frames).
  - `scenario_test.dart`, skipped without `VBIE_FFI_LIB`: `scenario button matches the Rust goldens`.
  - Conformance: `scenario_images_match button/00` … `button/09` on Web (`@napi-rs/canvas`) and Flutter (`dart:ui`).
  - A tampering check in each runner: `a_wrong_event_fails_the_runner`, where the runner applied to a copy of the scenario whose step 4 expects `[]` throws or fails with a message naming step 4.
- [ ] **Step 2:** both suites → FAIL.
- [ ] **Step 3: Implement** per Interfaces.
- [ ] **Step 4: Verify**
  - `scripts/build-wasm.sh && pnpm --filter @vbie/web test && pnpm --filter @vbie/web exec tsc --noEmit && pnpm --filter @vbie/web lint` → PASS.
  - `(cd core && cargo build -p vbie-ffi --release) && cd runtimes/flutter && VBIE_FFI_LIB=… fvm flutter test && fvm dart analyze --fatal-infos` → PASS.
  - The three runtimes produced identical bytes for every frame: this is the P3a done proof, so record "button scenario: 10/10 frames byte-identical on Rust, TS and Dart" in the report.
- [ ] **Step 5: Commit** `test: run the button scenario on the web and Flutter runtimes` (+ Co-Authored-By line).

---

### Task 13: Galleries, ADR-0007 and agent guides

**Files:**
- Create: `examples/web-gallery/src/EventLog.tsx`, `examples/flutter-gallery/lib/interaction.dart`, `examples/flutter-gallery/test/interaction_test.dart`, `docs/adr/0007-state-machine.md`
- Modify: `examples/web-gallery/src/App.tsx`, `examples/flutter-gallery/lib/main.dart`, `AGENTS.md` (status "P3a done: state machine engine and runtimes"; repo map adds `fixtures/scenarios`, `golden-scenario`, `scripts/check-forward-compat.sh`), `core/AGENTS.md` (invariant: "an interaction-group entry stays skippable: an older runtime must render the file correctly without it (ADR-0003, Call 1)")

**Interfaces:**
- Consumes: T9–T11 APIs.
- Galleries:
  - A "State machine" text field next to the fixture dropdown, prefilled by `stateMachineFor(fixture)`: `'Button'` when the file name starts with `button`, else empty (empty = play the first animation).
  - An event log under the grid: the last 20 events as `HH:MM:SS.mmm name payload`, newest first.
  - Players get the state machine and an `onEvent` that appends to the log. Pointer interaction needs no gallery code.
  - Web: `EventLog.tsx` is a list component; `App.tsx` holds the log state. Flutter: `interaction.dart` holds `stateMachineFor` and `List<String> appendEvent(List<String> log, VbieEvent e, DateTime at)` (max 20).
- ADR-0007 "State machine and interaction (P3)", sections Context / Decision / Consequences:
  - format: the skippable group, the content-stamped version, the property naming calls (Calls 1–2);
  - the engine step, mixing, exit time, triggers and events (Calls 3, 6, 7);
  - pointer space, hit rule and the `Leave` kind (Calls 8–9);
  - budgets;
  - the per-platform API (Call 10);
  - scenario conformance (Call 12) and the forward-compat check (Call 13).
  - Note that P3c appends masks.

- [ ] **Step 1: Write failing tests**
  - `interaction_test.dart`:
    - `stateMachineFor('assets/fixtures/button.vbie') == 'Button'`; `stateMachineFor('assets/fixtures/bounce.vbie.json') == null`.
    - `appendEvent` keeps 20 entries, newest first, formatted `12:00:01.500 success done` for `DateTime(2026, 12, 12, 12, 0, 1, 500)`.
- [ ] **Step 2:** `cd examples/flutter-gallery && fvm flutter test` → FAIL.
- [ ] **Step 3: Implement** the galleries and the docs.
- [ ] **Step 4: Verify** — full P3a gate:
  - Rust gate; `scripts/check-forward-compat.sh`; `scripts/check-ffi-keepalive.sh`.
  - `scripts/build-wasm.sh && pnpm -r test`; `pnpm --filter web-gallery exec tsc --noEmit && pnpm --filter web-gallery lint && pnpm --filter web-gallery build`.
  - `cd runtimes/flutter && VBIE_FFI_LIB=… fvm flutter test && fvm dart analyze --fatal-infos`; `cd examples/flutter-gallery && fvm flutter test && fvm dart analyze --fatal-infos && fvm flutter build ios --simulator --debug`.
  - P1/P2 goldens and fixtures unchanged since the branch base (`git diff --stat 50026ed -- fixtures ':!fixtures/button*' ':!fixtures/scenarios' ':!fixtures/golden*/button'` lists nothing but `fixtures/README.md` and `golden-img/overrides.json`, if Task 7 needed an override).
  - Manual check, screenshots to `docs/progress/img/p3a-<step>.png` for the controller:
    1. `pnpm --filter web-gallery dev`: pick `button.vbie`, hover (light blue, larger), press (dark, `press` logged), release, then hover off (back to idle).
    2. Flutter gallery on the iOS simulator: the same, plus a touch tap that ends in idle.
    3. Both galleries with an empty state machine field play the Idle animation.
- [ ] **Step 5: Commit** `feat(examples): make the button clickable in both galleries and record ADR-0007` (+ Co-Authored-By line).
