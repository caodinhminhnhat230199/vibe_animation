# ADR-0007: State machine and interaction (P3)

Status: Accepted (P3a, P3b, P3c). P3c completes masks in this ADR.

## Context

P3 makes vbie files interactive: a designer builds a button whose idle, hover, pressed and success looks are driven by pointer input and by the host app, and the app hears back through events. The model follows Rive: a file carries **state machines** (layers of Entry / Any / Exit / Animation / Blend1D states, transitions with conditions, exit time and cross-fade), **inputs** (bool, number, trigger), **pointer listeners** on shapes, and **events** (keyed on animations or fired on state enter/exit).

P3 is built in parts; P3a (this record) adds the format, one engine in `vbie-runtime`, and the Web, React and Flutter APIs. It is done when `fixtures/button.vbie.json`, built by a script of editor-core commands, plays one scripted interaction scenario with byte-identical draw lists on Rust, TS (WASM) and Dart (FFI), and with image goldens from `vbie-raster`; P1/P2 files play as before, and runtimes older than P3 still play the new file's first animation.

Every design call and review ruling of P3a is below with its reason. This ADR stands alone: the plan and task ledgers it was distilled from are not kept in the repository. Format rules: ADR-0003. Draw list: ADR-0004 (unchanged by P3a).

## Decision

### Format (Calls 1 and 2)

- **The interaction group is skippable.** Keys 400–499 form the group `interaction` with `"skippable": true, "since": "1.1"`; registry `format` is 1.1. A skippable entry raises the written `version` but never `minRuntime`.
  - Why: ADR-0003 makes an old reader refuse any file whose `minRuntime` is above its own, so "new types since 1.1 raise `minRuntime`" and "an older runtime plays the first animation" cannot both hold. Old readers already skip unknown types and drop their children, and a file whose only new content is interaction objects draws correctly without them.
  - Masks (P3c) change what old readers draw, so they are **not** skippable and raise `minRuntime`.
- **Only the introducing version is skippable.** Codegen sets `skippable` on a `TypeDef` / `PropDef` only when its key lies in the group *and* its `since` equals the group's `since` (it rejects an entry older than its group). Later additions to the group (types, properties, enum values, widened owners/targets/parents) raise `minRuntime` as usual.
  - Why: a 1.1 runtime knows the group, so it does not skip it; a 1.2 interaction property or enum value it does not know would make it fail on the value. Only readers older than the group may skip it.
- **Files say their version by content.** `Document::format_version()` is the newest `since` of every type, property and enum value the document uses, skippable ones included, at least 1.0 and never below `minRuntime`; both writers write it as `version`. Readers accept any minor of major 1.
  - Why: P1/P2 files keep `version 1.0` byte-identical (goldens unchanged), and the button says `version 1.1, minRuntime 1.0`.
- A new skippable type as an *owner* of an existing property needs no `since` bump on the property: an old reader never sees that owner.
- **Property names are global and have one kind**, so P3 reuses properties by widening owners: `name`, `x`/`y` (editor graph position of states), `speed` (AnimationState), `duration` (required) and `interp` (StateTransition), `time` (EventKey), `value` (NumberInput, NumberCondition, ListenerNumberChange, BlendAnimation). A BoolInput's default is `boolValue` and ListenerBoolChange uses `boolChange` (`setFalse`, `setTrue`, `toggle`), because `value` is a float.
- One enum `ConditionOp` (`equal`, `notEqual`, `less`, `lessOrEqual`, `greater`, `greaterOrEqual`) serves both conditions. On a BoolCondition, `equal` / `notEqual` are "is" / "is not"; any other op compares `(input ? 1 : 0)` with 1, so no op is an error.
- One `targetId` serves StateTransition (target state) and Listener (target node). Its targets are AnimationState, BlendState1D, ExitState, Shape, Group and **Image**; the runtime disables a wrong-kind target.
  - Image targets: a button made of a bitmap must be clickable; an Image hits inside its rectangle.
- `Event` (name, `payload` string) is a root object, like Animation. `EventKey` (child of Animation, `time`) and `StateEvent` (child of AnimationState / BlendState1D, `when` = enter | exit) reference it.

### Building (lenient build, strict budgets)

Building never fails on a valid document; an invalid reference disables only its item, so a half-edited file still plays.

- A condition on an input of the wrong kind or of another state machine never holds. A transition whose target is not an Animation, Blend1D or Exit state of the same layer is disabled (Entry and Any are never targets: entering them has no meaning). An action on a wrong-kind input is dropped. A BlendState1D whose input is not a NumberInput of the machine reads 0.
- **Artboard ownership:** a state machine belongs to the artboard that owns the first animation its states reference, in file order of states, a BlendState's animations at its position; none resolvable → the first artboard. An AnimationState or BlendAnimation on another artboard's animation plays nothing (a BlendAnimation is dropped).
  - Why: the format has no explicit owner, and file order is stable across writers; a machine never poses nodes of two artboards.
- `Instance::new(file, ab, Some(name))` looks only in the chosen artboard; missing → `RuntimeError::StateMachineNotFound(name)` (FFI `VBIE_ERR_NOT_FOUND`, message `artboard or state machine not found`).

### Engine step (Calls 3, 6 and 7)

`Instance::advance(dt)` with a state machine; `dt` that is not finite or is negative counts as 0 and the step still runs.

1. Apply the queued pointer events in order; listener actions change inputs and queue events.
2. Per layer, in file order, unless the layer is at Exit: if a mix is running and its transition is not `interruptible`, skip evaluation. Otherwise take the first transition that is enabled, whose conditions all hold (none = always) and whose exit-time gate passes, from the AnyState's transitions (skipping those that target the current state), then the current state's. Firing queues the source's `exit` StateEvents, then the target's `enter` StateEvents, starts the target fresh, and starts a mix when `duration > 0`. **At most one transition per layer per advance**, so a cycle of unconditional transitions can never loop.
3. Advance the current state's animations and the mix source's by `dt × Animation.speed × AnimationState.speed` (a non-positive product plays nothing), the mix clock by `dt`.
4. Pose, clear every trigger, regenerate dynamic paths, and return true iff a float or color slot changed.

- **Triggers** live for exactly one advance: fired between advances or by a listener in step 1, seen by every layer, cleared at the end (a trigger is an instant: it must not fire a second transition later).
- **Entry / Exit:** a fresh layer is at its first EntryState (a layer without one is inert). At ExitState the layer stops: nothing is posed and values persist (the last pose stays on screen, as when a one-shot animation ends).
- `Instance::new` with a state machine runs one `advance(0.0)`, so the first draw shows the initial state and its `enter` events are queued (no blank or base-pose first frame).
- **Exit time:** `exitTime > 0` gates a transition on `elapsed ≥ exitTime × duration` of the current state's animation (`elapsed` is unwrapped: 1.5 on a loop is one and a half loops). The gate is met when the current state is not an AnimationState with a resolved animation, or when its speed product is ≤ 0.
  - Why: such a state never reaches the time, and a gate that can never open would make the transition dead.
- **Fresh on an accepted step:** a state starts *fresh* (time 0, elapsed 0); the first moving advance also passes `t = 0`, so a key at 0 fires once. `fresh` clears on any accepted step, not on a value change.
  - Why: clearing on a value change re-fired the start key after a step of exactly one cycle and made a one-shot sitting at its end fire forever.

**Pose and mixing (Call 6, amended).** Only keyed slots are written; values persist between advances, as in P1.

- Not mixing: apply the current state at weight 1 (plain assignment, as P1 `apply_animation`).
- **Mix snapshot:** a mix snapshots the slots on its first play. Each advance restores the snapshot for the current pose's targets, applies the source at weight 1, then the current pose at weight `m = interp(min(t / duration, 1))` (linear without `interp`): floats `a + (b − a)·m` in f64, colors `lerp_color`. At `t ≥ duration` the mix ends.
  - Why: blending toward the previous frame's value made the cross-fade depend on the frame rate (y 70 vs 90 at t = 0.5 in review).
- **Pose source on interrupt:** a transition that interrupts a running mix makes the previous blended pose the new source.
  - Why: dropping the old source popped visibly (18 → 90 in review).
- The mix source is the current state at firing time, also for AnyState transitions (the AnyState itself has no pose to fade from).
- **BlendState1D:** blend animations sorted by `value` (ties keep file order); at or below the first → the first, at or above the last → the last, else the neighbours `lo`/`hi` at `w = (v − lo)/(hi − lo)`. **Base value:** a slot keyed by only one neighbour blends from the slot's base value, not from the current value.
  - Why: blending from the current value is frame-rate dependent, like the mix above.
- A state-machine instance marks every path any animation of the artboard reads as dynamic in its `PathCache` (which animation plays is decided at run time, so the cache cannot know it up front).

**Events (Call 7).** `Instance::drain_events()` returns and clears the queue (`Event { name, payload }`, both `Arc<str>` shared with the file, so queueing never copies a string).

- An EventKey fires when the playhead passes it: forward `from < t ≤ to`, backward `to ≤ t < from`, a loop wrap passes `d` then 0, and a `seek` makes the start inclusive. Each key fires at most once per advance (a `dt` longer than a cycle fires each key once). Every animation a state advances fires its keys (both blend neighbours, all blend animations); a mix source does not (a fading-out state must not fire its events again). Without a state machine, the first animation's keys fire too (an app can listen to a plain animation).
- **Order** within one advance: listener events (step 1); then per layer in file order: the transition's StateEvents (source exit, then target enter), then EventKeys, animation by animation in player order (Blend1D by value), playhead order within an animation, ties in file order.
  - Why: one deterministic order is what makes the scenario byte-identical across runtimes.
- **The cap:** at most `MAX_EVENTS = 64` wait; later ones are dropped until the host drains, and a key crossing stops at the remaining room.
  - Why: a host that never drains must not grow memory without bound.

### Inputs (Call 4)

`set_bool` / `set_number` / `fire_trigger` write at once (the getters see it; transitions see it at the next advance, so every input change goes through the same deterministic step). Unknown name, wrong kind, non-finite number or no state machine → `false`, no change (a host typo or a stale name must never break playback; the wrapper warning surfaces it). Duplicate names: the first input in file order wins (deterministic on every runtime; names stay plain strings, with no uniqueness rule the format would have to enforce). Wrappers never throw on a bad name or value.

- **Warning policy per runtime:** web warns with `console.warn` once per unknown name per player, in every build (React goes through it, so a recreated player warns again); Flutter `debugPrint`s once per name per controller, in debug mode only (a controller outlives reloads).
  - Why: the spec asks for "a debug warning". Flutter has a debug mode to key it on; a web bundle has no standard one, and a silent typo costs more than one console line.
- **Non-finite `setNumber`** (NaN, ±infinity) is a no-op with its own warning, `setNumber("<name>") ignores a non-finite value (<value>)`, under the same policy; Flutter does not queue it. Why: reporting it as an unknown input sent authors to the wrong cause.

### Pointer and hit testing (Calls 8, 9 and 11)

- **Hit rule** = the P2 editor rule, moved down: inside the node's fill rule, or within `stroke/2 · √|det(world)| + tolerance` of its outline, tolerance 0 for listeners. Images count as filled. A Group target hits when any Shape/Image in its subtree hits. No occlusion, opacity or clipping: listeners on overlapped shapes all hit. Why: the runtime hits what the editor's hit test shows the designer, with one implementation; occlusion would need a z-order walk per event and is deferred.
- **Shared code:** the hit code moved (`git mv`) from `vbie-editor-core` to `vbie_runtime::hit` (`path_aabb`, `flatten`, `contains`, `distance`, `node_hit`); the editor uses it and keeps no copy, and no runtime crate depends on an editor crate.
- **Pointer space:** `Instance::pointer(kind, x, y)` takes `x, y` in the view space of the last successful `draw` (the inverted fit; the last good inverse is kept when the fit is singular). Before any draw, with no state machine, or with non-finite coordinates → `false`, dropped (without a draw there is no view to invert). With no listeners it returns `true` without queueing (nothing can react, so there is nothing to queue, and a host does not see a spurious failure).
- Kinds: `Down = 0, Up = 1, Move = 2, Leave = 3`. **`Leave`** (not in the spec) means the pointer left the view or a touch ended; it is a miss for every listener, so `exit` fires.
  - Why: without it, a hover set by a touch or a pointer that left the canvas would never end.
- Events queue in artboard coordinates and apply at step 1 of the next advance, against the pose of the last advance (the pose the user saw when they pointed, and pointer handling stays inside the deterministic step). A `Move` replaces a queued `Move` at the tail (a fast mouse between two frames needs only its last position, and the queue stays within budget).
- Per event, per listener in file order: a hit on a non-hovered listener → hovered (fires on `enter`); a miss on a hovered one → not hovered (fires on `exit`); then `down`/`up`/`move` listeners fire when the kind matches and it hits. Firing runs the actions in file order. Each listener's hit is computed once per event per target (listeners on one target share it, which bounds the per-event cost).
- `Instance::reset()`: with a state machine, slots back to base, inputs to defaults, layers to Entry, hover cleared, both queues cleared, then `advance(0.0)`. Without one: `seek(first animation, 0)` and the event queue cleared. Why: reset means "as freshly loaded", without the cost of rebuilding the instance.

**Wrapper pointer rules (all runtimes, parity):**

- **Paused players** drop pointer input except `leave`: a paused view does not react, but a hover can still end.
- **Primary pointer only, main button only** (DOM `isPrimary` and `button ≤ 0`; Flutter: the first pointer down and `kPrimaryButton`): a second finger or a right click must not press the button.
- **Touch Leave:** a non-mouse up sends Up, then Leave (a finger or pen has no hover). DOM `pointerleave`/`pointercancel` and Flutter `MouseRegion.onExit` and pointer cancel send Leave.
- **touch-action:** the web player sets `touch-action: manipulation` on its canvas only when the computed value is `auto` (no double-tap zoom delay). A consumer that needs drags sets `touch-action: none` by class or style, and the player never overrides it.
- **Padding:** the web player maps `offsetX/Y` (CSS pixels of the padding box) to backing-store pixels by the CSS size, so the canvas must have no CSS padding (documented in `@vbie/web`). Why: reading the computed padding per event would force a style read on every pointer move; a rule costs nothing.

### Platform API (Call 10)

- **Rust:** `set_bool`, `set_number`, `fire_trigger`, `get_bool`, `get_number`, `inputs`, `drain_events`, `pointer`, `reset` on `Instance`; `events_json` / `inputs_json` encode compact JSON for the bindings.
  - `current_states()`: per layer in file order, the object id of its current state (an ExitState included), `None` for an inert layer; empty without a state machine. Why: P3b's Preview highlights the active state, and the runtime is the only place that knows it.
  - `seek` returns `false` on a state-machine instance (use `reset`). Why: a seek rebuilt the path cache for one animation, which broke the "every animation is dynamic" marking, while `advance` kept driving the machine.
- **C ABI:** `vbie_set_bool`, `vbie_set_number`, `vbie_fire_trigger`, `vbie_get_bool`, `vbie_get_number`, `vbie_inputs`, `vbie_events` (drains), `vbie_pointer`, `vbie_reset`; strings are nullable NUL-terminated UTF-8 and every function catches panics. `vbie_pointer` refuses a kind above 3 and a non-finite point. The getters write `*out_value` with `write_unaligned` (any alignment) and may run beside other reads, but never beside a mutating call on the same instance. **WASM:** the same names on `WasmInstance`; its constructor throws a `JsError` for an unknown artboard or state machine.
- **Web (`@vbie/web`):** `setBool`, `setNumber`, `fireTrigger`, `getBool`, `getNumber`, `inputs`, `pointer`, `play`, `pause`, `reset`, `on('event', cb)` (returns an unsubscribe). **React:** `stateMachine` and `onEvent` props, a ref handle and `useVbie()`. **Flutter:** `VbieController` methods and `VbieView.stateMachine` / `onEvent`. `getBool` / `getNumber` are additions to the spec.
- **Listener error isolation:** a throwing event listener never stops delivery or the ticker. Web rethrows it asynchronously (`queueMicrotask`) and keeps delivering; Flutter reports it with `FlutterError.reportError` and keeps delivering. A web listener unsubscribed during delivery is not called for the remaining events; a player destroyed by its own listener stops delivering.
  - Why: an app's `onEvent` that throws (or navigates away) must not freeze every animation on the page.
- **Queue rules:** React and Flutter queue `setBool` / `setNumber` / `fireTrigger` / `reset` made before the file has loaded and apply them in order once it has (getters return `undefined` / `null`, `inputs` is empty until then). On both, queued sets collapse by (kind, name) keeping the last value at the place of the first, triggers queue as made, and a queued `reset` drops the inputs queued before it. React also queues `play` / `pause` (the last one wins; a reset keeps it, since Flutter's play state is not queued at all). Flutter also: a reload detaches the controller first so calls queue for the new file, and a failed reload re-attaches the old file.
  - Why: apps set inputs in `initState` / a mount effect, before the asynchronous load finishes; collapsing bounds the queue.

### Budgets (untrusted input)

| Budget | Value | When over |
|---|---|---|
| `MAX_STATES` per state machine (Entry/Any/Exit included) | 1024 | `Instance::new` → `NotSupported("state machine with more than 1024 states")` |
| `MAX_LISTENERS` per state machine | 256 | `NotSupported("state machine with more than 256 listeners")` |
| Listener target node ids, all listeners of a file | 2^20 | later listeners are disabled (hostile files only) |
| Transitions per layer per advance | 1 | the next advance continues |
| `MAX_EVENTS` queued | 64 | later events dropped until drained |
| `MAX_EVENT_NAME` / `MAX_EVENT_PAYLOAD`, UTF-8 bytes per Event | 1 KiB / 64 KiB | the Event is dropped at build with every EventKey, StateEvent and action on it; counted by `File::rejected_events`, warned by `vbie validate` |
| `MAX_POINTER_EVENTS` queued (moves coalesce) | 32 | `pointer` returns `false` |

Why: file bytes, input names, pointer coordinates and `dt` are untrusted. These bound memory and per-advance time (review measured a hostile 256 listeners × 4097-node group × 32 events at 267 ms per advance: slow but bounded), and no panic path is reachable from them.

- The event string caps exist because the format caps only the file size: a 2 MiB payload keyed 64 times filled the queue with 128 MiB and one drain with an 805 MB JSON string, every frame, and an allocation failure aborts the host (no `catch_unwind` catches it). With the caps and shared strings, one drain is at most 64 × 6 × 65 KiB ≈ 25 MB of JSON (every byte a control character, escaped as `\u00XX`), and the queue holds no copies.

### Conformance (Calls 12 and 13)

- **Scenarios:** `fixtures/scenarios/<name>.json` names a fixture, artboard, state machine, view and steps of actions (`pointer`, `setBool`, `setNumber`, `fireTrigger`), `advance` and expected `events`. The runner is identical in Rust, TS and Dart: create, `invalidate_paths()`, draw frame `00`, drain = `initialEvents`; per step apply the actions (a failed action fails the run), advance, `invalidate_paths()`, draw frame `NN`, drain = `step.events`. The scenario set is derived from the files in `fixtures/scenarios/` on every runtime, so a new scenario is picked up everywhere without a list to keep in sync. Every frame stands alone (all path and image definitions). Goldens: `fixtures/golden-scenario/<name>/NN.{bin,txt,png}`; TS and Dart compare their bytes with the Rust `.bin` and replay it against the `.png`. The button scenario ends with an extra advance so a dropped leave/exit is caught.
- **Forward compatibility** is tested twice: a Rust test that stripping every 400–499 object leaves the button's first-animation frames unchanged, and `scripts/check-forward-compat.sh`, which builds `vbie-cli` from the pre-P3 commit `af0525f` (tip of `feat/p2-editor`; it was `573fa0f` before the 2026-12-14 authorship rewrite, see `docs/process/ledgers/sha-map.txt`) and checks it validates the button files and dumps the same frames as today's CLI. Its failure path is tested too: CI runs it with `OLD_CLI=/usr/bin/true` (a binary that prints nothing) and requires it to fail, so a check that silently passes is caught.

## Consequences

- One engine in Rust plays state machines everywhere; the wrappers only forward input and deliver events, so behaviour cannot drift per platform, and the scenario goldens prove it byte for byte.
- Interaction files open on older runtimes (first animation), and P1/P2 files and goldens are unchanged.
- An interaction-group entry stays skippable: an older runtime must render the file correctly without it. Anything that changes what is drawn without the group (masks) must go elsewhere and raise `minRuntime`.

### Known limitations

- Pointer events between two frames apply together at the next advance. A click whose down and up land in the same frame sets and clears `pressed` before the transitions run, so the Pressed state (and its `press` event) is skipped. Real clicks span frames; automated ones may not.
- No occlusion: overlapping listener targets all hit. Opacity and clipping are ignored by hit testing.
- A listener target is a whole node subtree; the listener node budget is a flat cap (store subtrees as node ranges if real files hit it).
- The event queue drops past 64 until drained; hosts that never drain lose events.
- A pen gets Up then Leave on lift, so its hover may flicker between strokes.
- A trigger fired while a non-interruptible mix runs is dropped: triggers live one advance, and the layer skips evaluation until the mix ends. In the button, the Any → Success transition is non-interruptible for 0.15 s. Use a bool input for a request that must survive a running mix.

### Deferred

- `VbiePlayer.pointer()` (the public web method) is not gated by pause; the forwarding path is. Gate it like Flutter if a host forwards its own pointers to a paused player.
- cbindgen still logs `Skip vbie-ffi::EMPTY - (not pub)` despite `[export] exclude`; the header is unaffected.

## P3b — Editor

P3b adds state-machine authoring and interactive Preview to the editor (`vbie-editor-core`, `vbie-editor-wasm` and `@vbie/editor`) without changing runtime crates or the format registry. Every design decision and review ruling is recorded below.

### Decisions (Calls 1–14)

1. **Nested `stateMachines` and `events` queries.** One `{"query":"stateMachines"}` returns each StateMachine with its `inputs`, `layers` (with `states`, `transitions`, `conditions`) and `listeners` nested; `{"query":"events"}` returns root Events. *Why:* inputs and listeners belong to a machine, and returning one snapshot per revision keeps the UI consistent (like `animations`).
2. **Graph positions.** States store optional `x`/`y` node centres in graph units. Missing coordinates resolve to a grid position by file index `i` within the layer: `x = 80 + 160·(i mod 4)`, `y = 60 + 100·⌊i/4⌋`, so P3a files without stored positions lay out legibly without modifying the file; a drag writes both.
3. **Compound commands expanding to primitives.** `addStateMachine`, `addLayer`, `addState`, `addInput`, `addListener`, `addListenerAction`, `addEvent`, `addTransition`, `addCondition` and `addEventKey` expand into primitive `create`/`set` operations (as P2c Call 6). *Why:* single-step exact undo, `resolve`/commit validation stays centralized, and semantic checks validate what the runtime would silently disable (wrong-layer targets, cross-machine inputs, wrong-kind targets/inputs, duplicate fixed states). `StateEvent` and `BlendAnimation` need no extra cross-checks beyond validation and use primitive `create`.
4. **`addCondition` uses `operator`.** *Why:* `op` is the outer command discriminator tag; values are `ConditionOp` names.
5. **`addListenerAction` command.** Appends one `ListenerAction` to an existing Listener with the same input/event checks as `addListener`, so adding an action from the UI inspector is one undoable command.
6. **Widened commands for EventKeys and transitions.** `moveKeyframe` and `deleteKeyframe` accept `EventKey` ids (clamped to `[0, duration]`, never deduplicating colliding times because two events at the same timestamp both fire), and `setInterpolation` accepts `StateTransition` ids for the mix curve.
7. **Idempotent `addEventKey`.** Reuses an existing `EventKey` for the same `eventId` within `KEY_EPSILON` of `time` (`created: [that id]`, no change), matching `setKeyframe`.
8. **Fixed states (Entry, Any, Exit).** `addStateMachine` and `addLayer` auto-create Entry `(80, 60)`, Any `(80, 160)` and Exit `(560, 60)` in a new layer. `addState` forbids a second Entry/Any/Exit in the same layer; the UI allows moving them but never deleting them (the core's primitive `delete` still handles raw commands, as the runtime treats a missing Entry as inert).
9. **Cascading deletes through `delete`.** Deleting a referenced object cascades cleanly in the same undo step: state → incoming/outgoing transitions; input → conditions, listener actions, BlendState1D; event → EventKeys, StateEvents, `fireEvent` actions; animation → AnimationStates; Shape/Group/Image → listeners. Validation continues to hold and one `⌘Z` restores everything.
10. **Preview runs inside `vbie-editor-core` (`Editor::play_*`).** `play_start(stateMachineId)` instantiates `vbie_runtime::Instance` on the current preview `File` using an artboard-sized `Fit::Contain` (identity) viewport so pointer coordinates are in artboard units. *Why:* runs the exact cross-platform runtime engine in one WASM module, preserves the editor's zero-copy draw-list buffer, exposes `play_current_states` for graph highlighting, and gives the future AI agent the same preview control. Any document mutation (`bump`) or `open` drops the session (`NotPlaying`); `play_start` rejects machines sharing a duplicate name because the runtime resolves machines by name.
11. **Panel placement.** The State Machine panel shares the Animate-mode bottom panel via tabs (`Timeline | State Machine`). Selecting a state or transition switches the right column to `SmInspector` while the State Machine tab is visible; canvas or layer presses clear `graphSel`. Preview switches to the State Machine tab even if entered from Design mode and restores mode/tab on exit.
12. **Preview mode (`⇧Space` / `Esc`).** Toolbar `Preview` (`⇧Space`, handled before Space panning) calls `edit(() => {})` to commit/finish open gestures, snapshots `{ tool, selection, editing, mode, tab }`, clears `editing`, and starts `play_start`. While previewing, `makeEdit` refuses (`Leave Preview to edit`), undo/redo/clipboard shortcuts are ignored, editing panels carry the native `inert` attribute, `Viewport` hides tool/selection overlays and forwards primary canvas pointers via `pointerKinds` while allowing camera/preview/`Esc`, `InputsPanel` renders live bool/number/trigger controls plus a capped 50-item Event log, and `StateGraph` highlights active states (`.sm-node.active`). Exiting stops the session, calls `core.invalidateDraw()`, and restores/prunes UI state.
13. **Duplicate input names in UI.** Because the runtime addresses inputs by name (first wins), `InputsPanel` blocks renaming an input to a name already present in the machine (`An input named "<name>" already exists`); default auto-names (`Bool N`, `Number N`, `Trigger N`) are unique via `next_name`.
14. **`summary` unchanged.** State machines are root objects omitted from `summary`; agents query `stateMachines` and `events` directly.

### Review Focus rulings

- **Graph node drags:** A node drag in `StateGraph` uses one `LiveEdit` via `edit(…, live)`, tracks capture-phase drag gating (`window` listeners, only `Esc` passes and clipboard events stop during drag, click suppression scoped strictly to `<svg>` via `setTimeout(..., 0)` clear so `.sm-bar` buttons stay clickable, and `-0` normalized before comparing start coordinates). Zero-delta drags cancel without creating an undo step.
- **Connect & pan gestures:** Dragging from a state port to connect a transition and dragging empty graph space to pan are UI-only gestures (no `LiveEdit` transaction) under the same capture-phase gate; dropping a transition onto Entry/Any/empty space or cancelling applies nothing, while a valid drop applies one `addTransition` and selects the new edge.
- **Cascading deletes & UI pruning:** Every core notification runs `pruneMachine` and `pruneAnimation`; deleting a referenced animation/input/event/shape clears stale `graphSel` cleanly and one `⌘Z` restores the full graph and timeline.
- **Preview read-only & input focus:** `editable()` in `app/dom.ts` ignores text/number/select fields but lets `Esc` and `⇧Space` work from live Preview checkboxes and range sliders; unexpected session drops (`notPlaying`) exit Preview through the full cleanup path (including `pruneAnimation` and `sync`).
- **Focused graph delete:** `⌫`/`Delete` inside `.sm-graph` deletes only the selected non-fixed state or transition and stops propagation so canvas shapes are never affected.

### Known limitations (P3b)

- Deleting an input whose condition was the last condition on a transition cascades the condition out, leaving that transition unconditional.
- Duplicate input names remain first-wins in the runtime (the UI blocks duplicate renames, while raw commands or hand-edited files can still create duplicates).
- Preview re-queries `playInputs()` and `playCurrentStates()` each frame during `stepPreview` (negligible at interactive frame budgets, matching Animation playback).

## P3c — Masks

P3c adds non-skippable alpha and luminance masks (with `invert`) across the format, `vbie-draw`, `vbie-runtime`, `vbie-raster`, `@vbie/web`, `vbie_flutter`, and `@vbie/editor`.

### Decisions (Calls 1–8)

1. **Format registry (`spec/registry.json`, since `1.1`, not skippable).** Added `MaskMode` (`none = 0`, `alpha = 1`, `luminance = 2`, `since: "1.1"`) and non-skippable `Shape` properties `115 maskMode` (`MaskMode`, default `none`) and `116 invert` (`bool`, default `false`, `since: "1.1"`) inside the core `shapes` group. *Why:* a masked file looks completely wrong if an older runtime drops the mask; placing these outside `interaction` raises `minRuntime` to `1.1` whenever any `Shape` sets a non-default `maskMode` or `invert = true`, so pre-P3 readers reject it with `UnsupportedVersion` (verified by `scripts/check-forward-compat.sh`), while `1.0` files keep their `1.0` headers byte-identical. Neither property is animatable in P3c.
2. **Draw list v1.1 opcodes (`0x10..0x12`, ADR-0004).** Added `0x10 MASK_BEGIN mode:u8` (`0` = alpha, `1` = luminance, `2` = alpha inverted, `3` = luminance inverted), `0x11 MASK_CONTENT`, and `0x12 MASK_END`. `minRuntime: 1.1` guarantees an older replayer rejects the binary file before decoding unknown opcodes.
3. **Sibling mask scoping & emitter (`vbie-runtime/src/emit/mask.rs`).** Inside any parent's ordered children (`Artboard` or `Group`), a `Shape` with `maskMode != none` becomes a mask for the contiguous run of subsequent non-mask siblings `[m + 1 .. next_mask)`. A mask `Shape` is excluded from its parent's normal drawable count, emitted at parent opacity factor `1.0` and `Normal` blend (any multi-target outer parent `opacity < 1.0` wraps only the masked content run, or collapses onto a single-drawable target), and preserves any upstream `ClipPath` on outer `SAVE`/`LAYER_BEGIN`.
   - **Degenerate masks:** a mask with `maskMode == none` or no target drawables emits nothing; an `invert: false` mask with zero mask paint operations hides its target run cleanly; an `invert: true` mask with zero mask paint operations lets the unmasked target run draw normally; animated shapes whose bounds collapse to empty on a frame emit a no-op mask pass under `MASK_BEGIN` so `invert: true` still reveals targets while `invert: false` reveals nothing.
4. **Reference & platform replay parity (`vbie-raster`, `@vbie/web`, `vbie_flutter`).**
   - `vbie-raster/src/mask.rs`: renders mask & content into temporary buffers at the outer layer transform, converts luminance via Rec.709 (`0.2126*R + 0.7152*G + 0.0722*B`) directly on premultiplied RGBA channels (since premultiplied RGB already equals `channel * alpha`, avoiding unpremultiply-divide drift), applies `invert` (`alpha = 255 - alpha`), combines with content (`src_in` / `src_out`), and writes through the active outer clip in one pass.
   - `@vbie/web` (`runtimes/web/src/render/mask.ts`): uses a pooled pair of offscreen `maskCtx`/`contentCtx` canvases per active mask level (`alpha` masks stay 100% GPU via `destination-in` / `destination-out`; `luminance` masks run `getImageData` Rec.709 premultiplied conversion), safe on `0×0` canvases.
   - `vbie_flutter` (`replay_painter.dart`): uses `canvas.saveLayer` + inner `BlendMode.srcIn` / `BlendMode.srcOut`. For luminance modes (`1`, `3`), draws an opaque black `0xFF000000` (`BlendMode.src`) backing layer underneath the `ColorFilter.matrix` luminance-to-alpha layer so Flutter's unpremultiplying `ColorFilter` scales luminance strictly by the mask's painted alpha (preserving semi-transparent edges identically to `vbie-raster` and `@vbie/web`).
5. **Depth budget & malformed-stream safety.** Every replayer enforces a 2-slot share of `MAX_LAYER_DEPTH = 32` (`depth + 2 <= 32`) before allocating mask offscreen layers (degrading to clipped/save isolation beyond 16 concurrent nested masks/layers). Malformed streams (`MASK_CONTENT`/`MASK_END` without `MASK_BEGIN`, incomplete `MASK_BEGIN` hitting EOF or `MASK_END` without `MASK_CONTENT`) unwind cleanly and discard partial masks (`BlendMode.clear` / dropped scratch buffer) without leaking onto the parent layer or panicking.
6. **Canonical fixture & 3-runtime conformance (`fixtures/masks.vbie.json`).** 320×240, 75 objects (`version 1.1`, `minRuntime 1.1`), testing all 4 mask modes (`alpha`, `alpha + invert`, gradient `luminance`, nested `Group` `luminance + invert`), upstream `ClipPath`, and animated mask/target keyframes. All 52 golden PNG comparisons across Web (`@napi-rs/canvas`) and Flutter (`dart:ui`) pass within default tolerances with zero `overrides.json` entries.
7. **`tree()` `"mask"` field & `@vbie/editor` mask UI.** `vbie-editor-core`'s `tree()` attaches optional `"mask": "alpha" | "luminance"` on `Shape` nodes only when set; `LayersPanel` renders a compact `M`/`L` badge (`aria-label="Alpha mask"` / `"Luminance mask"`) and a `Shape`-only right-click menu (`"Use as mask"` / `"Stop using as mask"`); `DesignPanel` adds `Mask` (`None` / `Alpha` / `Luminance`) and conditional `Invert` without keyframe toggles.
8. **Clean unsetting via `Command::Unset` (`unset` Ruling).** Because `Command::Set` in `vbie-editor-core/src/resolve.rs` rejects `null` values, disabling a mask (`"Stop using as mask"`, choosing `None`, or unchecking `Invert`) issues `{ op: 'unset', id, key }` so `maskMode`/`invert` leave `Object.properties`, returning `minRuntime` to `1.0` as soon as the last mask is removed.

### Review Focus rulings

- **Layer depth budget sharing:** Masks share the single `_layers` / `layer_depth` counter against `MAX_LAYER_DEPTH = 32` (`+2` per active mask) with `LAYER_BEGIN`, guaranteeing a bounded 32-surface budget even when masks and blend/opacity layers interleave.
- **Unclosed & reordered mask safety:** Every `ReplaySink` / `Replayer` handles mid-mask `SAVE`/`LAYER_BEGIN`, `MASK_END` before `MASK_CONTENT`, and EOF mid-mask without panicking or leaking partial mask pixels.
- **`M` / `L` layer badge vs `◐`:** Choosing `'M'` (Alpha) and `'L'` (Luminance) on `.layer-mask` gives designers an immediate mode distinction in the layer tree while keeping `aria-label` and tooltips descriptive.
- **Native gallery parity verification:** Rebuilding `runtimes/flutter/ios/vbie_flutter/Frameworks/VbieFFI.xcframework` via `scripts/build-ios.sh` verified identical 60 fps mask rendering on real iOS Simulator Metal/Impeller as well as Skia tests and `@vbie/web`.

### Known limitations (P3c)

- `maskMode` and `invert` are static per `Shape` (no animation keyframes; animated masks animate their transform, geometry path, fills, or stop colors instead).
- Mask targets are strictly subsequent siblings `[m + 1 .. next_mask)` inside the same parent `Artboard` or `Group` (non-`Shape` masks and multi-layer mask boolean compositing are out of scope).
- Beyond `MAX_LAYER_DEPTH = 32` concurrent offscreen layers (`16` nested masks), extra masks degrade to `save`/isolation without offscreen compositing.
