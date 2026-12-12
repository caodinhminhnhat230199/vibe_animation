# vbie P3 — State machine and interaction: design

Status: approved for execution. The user asked to start P3 and, as with P1 and P2, to proceed without further questions. Every "Call:" below is the author's decision and can be changed.

- **Parent spec:** `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html`: §3 (Interaction group), §7 (editor P3 row), §9 (public API), §19 (roadmap P3).
- **Prior decisions:** ADR 0006 (editor), which moved masks to P3.
- **Base:** branch `feat/p3-interaction`, forked from `feat/p2-editor` (573fa0f, P2 not yet merged). Commits stay local; no remote, no push.

## Intent

P3 makes animations interactive. A designer builds a state machine in the editor: states, transitions with conditions, inputs and pointer listeners, and previews it by clicking and hovering. App code then drives it with `setBool` / `setNumber` / `fireTrigger` and receives events.

Done criterion (parent spec §19): **a button with idle / hover / pressed / success states runs in an app on Web, React and Flutter, driven only by `fireTrigger` plus pointer input, and behaves the same on each.** Draw-list and image goldens of a scripted interaction scenario prove it.

## Goals

- Format v1.x additions in the reserved 400–499 range, all forward-compatible. An older runtime ignores state machines and plays the first animation, as it does today.
- One state-machine engine in the Rust core. The platforms never evaluate transitions or hit tests.
- The same public API on every runtime (§9): `stateMachine` option, `setBool` / `setNumber` / `fireTrigger`, `onEvent`, pointer forwarding with fit-aware coordinates, `play` / `pause` / `reset`.
- Editor:
  - a state machine graph;
  - panels for inputs, listeners and events;
  - an interactive Preview mode on the canvas;
  - every edit through the existing command bus. AI-agent parity comes for free.
- Masks, deferred from P2: alpha and luminance masks on every runtime.

## Non-goals (P3)

- Nested artboards / components (P5).
- Data binding / view models (P5).
- 2D blend states. Call: 1D blend and additive layers are in; 2D blend is P5.
- Keyboard listeners. Pointer only.
- Text (P4).
- iOS/Android native runtimes (P5).

## Anti-goals

- A platform deciding state transitions, hit tests or event timing itself.
- A P1/P2 file that plays differently. All existing goldens stay byte-identical.
- An editor-only state machine model. The editor edits the same objects the runtime plays.

## Approaches considered

1. **Rive-style layered state machine in the core, with flat objects (chosen).** StateMachine → Layer → State (Entry/Exit/Any/Animation/Blend1D) → Transition → Condition; Inputs; Listeners → ListenerAction; Events.
   - The model is well proven and maps 1:1 to the flat object list.
   - The editor and the AI agent use plain commands.
2. **A scripted model, e.g. expressions or JS-like callbacks in the file.** Rejected. It cannot be evaluated identically on every platform without an interpreter in core, it is not designer-friendly, and it is unsafe.
3. **Platform-side state handling: the core exposes animations only and apps switch them.** Rejected. It breaks "one source of logic" and the done criterion "only fireTrigger".

## Format additions (registry, range 400–499)

Every key is added to `spec/registry.json` and generated with codegen. `since` is 1.1, so `minRuntime` rises only for files that use them.

**StateMachine** (`name`). It is a root object with no parent, like Animation, and belongs to the first artboard by the same rule as animations (Call: resolved through the animations its states reference).

**Inputs** (children of StateMachine, each with `name`):
- `BoolInput` (`value`);
- `NumberInput` (`value`);
- `TriggerInput`.

**StateMachineLayer** (child of StateMachine, with `name`).

**States** (children of a layer):
- `EntryState`, `AnyState`, `ExitState`;
- `AnimationState` (`animationId`, `speed`);
- `BlendState1D` (`inputId`) with `BlendAnimation` children (`animationId`, `value`).
- Every state has editor-only `x` / `y` for the graph.

**StateTransition** (child of the source state):
- `targetId`;
- `duration` in seconds, with a cross-fade mix;
- `exitTime` (optional, 0..1 of the source animation; transition only after it);
- `interruptible` (bool);
- `interp` (optional cubic interpolator for the mix).

**Conditions** (children of a transition):
- `BoolCondition` (`inputId`, `op` is / isNot);
- `NumberCondition` (`inputId`, `op` < ≤ = ≠ ≥ >, `value`);
- `TriggerCondition` (`inputId`).

**Listener** (child of StateMachine):
- `targetId` is a Shape or Group, hit by its geometry;
- `pointerEvent` is one of down, up, enter, exit, move.

**ListenerAction** (children of a Listener):
- `ListenerBoolChange` (`inputId`, `value`: set / toggle);
- `ListenerNumberChange` (`inputId`, `value`);
- `ListenerTriggerChange` (`inputId`);
- `ListenerFireEvent` (`eventId`).

**Event** (child of the artboard or root, with `name` and an optional custom-string `payload`).
- `EventKey` (child of an Animation: `eventId`, `time`) fires when playback crosses that time.
- `StateEvent` (child of a state: `eventId`, `when` enter / exit).

**Mask.** `Shape.maskMode` is none / alpha / luminance, plus an optional `invert`. A shape with a mask mode masks its following siblings within the parent, the same scope as ClipPath today. Call: there is no new ClipPath-like object; it is a property on the source shape.

## Core engine (vbie-runtime)

**Placement.** A new `state_machine` module beside `animation`. `Instance::new(file, artboard, Some(sm))` instead of today's `NotSupported("state machine")` error.

**Per advance(dt), per layer:**
1. Apply pending input changes and pointer events.
2. Evaluate transitions: first from AnyState, then from the current state, in file order. The first transition whose conditions all hold (and whose exitTime has passed) fires. Call: at most one transition per layer per advance, so there are no infinite loops.
3. Advance the current and the mixing-out animations.
4. Mix the poses by transition progress: floats interpolate linearly, colors per channel.

Layers apply in file order, so later layers override earlier ones for the same property. Triggers reset at the end of the advance in which they were consumed or checked.

**Events.** Events are queued during advance: EventKeys crossed (including on loop wraps), StateEvents, and Listener fire-event actions. The host drains them once per frame with one call, which returns JSON or a compact list. Order is deterministic.

**Pointer input.**
- The host passes `(kind, x, y)` in view coordinates. The core inverts the fit matrix and hit-tests the listener targets on the current pose, reusing the P2 geometry query code moved into the runtime.
- enter and exit are tracked per listener.
- Call: hit testing uses the fill geometry plus stroke width. A Group target hits if any descendant shape hits.

**Determinism.** The same input and dt sequence gives byte-identical draw lists on every runtime, because only the core decides.

## Draw list and runtimes

**Masks.** Masks need new opcodes appended to draw list v1 (v1.1): `MASK_BEGIN mode` … content … `MASK_CONTENT` … `MASK_END`.
- Replay: render the mask source into an offscreen layer, render the content, then composite with destination-in (alpha) or a luminance-to-alpha conversion.
- Old replayers reject unknown opcodes, which is why the file's `minRuntime` rises. Call: core emits masks only for files that use them.
- Every runtime gets it: vbie-raster, Canvas2D and dart:ui. Image conformance fixtures cover it, with tolerance rules as in P1.

**FFI / WASM / TS / Dart APIs (§9):**
- `stateMachine` option; `setBool(name, v)` / `setNumber` / `fireTrigger`; `inputs()` listing;
- `pointer(kind, x, y)`, which wrappers call from DOM pointer events and Flutter `Listener`;
- `events()` drained each frame and surfaced as `onEvent` callbacks;
- `play` / `pause` / `reset`.
- Unknown input names are a no-op with a debug warning; the API never throws for them.
- React: `useVbie` exposes the same methods.

**Conformance.**
- Scripted scenarios in `fixtures/scenarios/*.json`: a fixture, a state machine, and a timed list of inputs and pointers.
- Each produces draw-list goldens per step on Rust, TS and Dart, plus image goldens via vbie-raster.
- The button fixture is the P3 done proof.

## Editor (P3b)

**Modes.** Design and Animate stay as they are. A new **State Machine** panel takes the bottom area, where the timeline is in Animate mode; tabs at the bottom switch between Timeline and State Machine.

**Graph.**
- Nodes are states. Drag moves a node through `x`/`y`, as one undo step.
- Drag from a node edge to create a transition.
- Entry, Any and Exit are fixed nodes.
- Layers appear as tabs.
- Selecting a transition shows its duration, exitTime, interruptible and conditions in the right panel. The right panel switches to state-machine context when the graph has focus.

**Inputs panel.** Add, rename and delete inputs; edit default values.

**Listeners panel.** Pick a target layer, the pointer event and the actions.

**Events.** Events are listed by name. An EventKey on the timeline is a ◆ row "Events" in the timeline.

**Preview mode (toolbar "Preview", key P is taken, so Call: ⇧Space toggles).**
- Runs the real state machine through the WASM instance.
- Canvas pointer events go to the core.
- The inputs panel turns into live controls: toggles, sliders and Fire buttons.
- Fired events appear in a log.
- Editing is disabled in Preview. Esc leaves it.

**Commands.** New core compound commands:
- `addStateMachine`, `addLayer`, `addState`, `addTransition`, `addCondition`, `addInput`, `addListener`, `addEvent`, `addEventKey`;
- deletes and sets through the existing `set` / `delete`.

The registry keeps the TS mirror and `command_schema` in sync automatically.

## Split (three sequential parts, each with its own plan)

- **P3a — Engine and runtimes.**
  - Registry and codegen.
  - Core state machine (layers, transitions with mix, conditions, blend 1D, triggers, events, listeners and pointer hit testing).
  - FFI and WASM APIs.
  - `@vbie/web`, `@vbie/react` and `vbie_flutter` APIs: inputs, pointer, events, play/pause/reset.
  - Scenario conformance on 3 runtimes.
  - The button fixture built by a core command script, with goldens.
  - Galleries get the button with clickable interaction.
- **P3b — Editor.**
  - State-machine commands in editor-core.
  - The graph panel, inputs, transitions and conditions, listeners, events and EventKeys.
  - Preview mode with live inputs and an event log.
  - A full walkthrough that builds the button in the editor and plays it in both galleries.
- **P3c — Masks.**
  - Format property, core emission and draw-list opcodes.
  - vbie-raster, Canvas2D and dart:ui replay, with image conformance.
  - Editor "Use as mask" in layer context, plus the property in the design panel.
  - ADR 0007 (state machine + masks) and the results page.

## Constraints (carried over)

All of P1/P2 still applies:
- Pinned toolchains; exact dependency versions at least two weeks old.
- No unwrap/expect outside tests; thiserror errors; `forbid(unsafe_code)` except in vbie-ffi; no panic across FFI.
- Per-crate coverage ≥ 90% (core crates + vbie-editor-core).
- Goldens are generated only by their tools.
- About 400 changed lines per task.
- The editor interaction rules in `editor/AGENTS.md`.
- Local commits only.
- The progress page `docs/progress/2026-12-12-p3-progress.html` is updated after every task.
- Subagents never kill processes they did not start.

## Left to the builder

- Exact Rust/TS/Dart type names and file splits.
- Registry key numbers within 400–499 and the effects range for masks. Call: mask keys go in shapes 100–199 if free, otherwise effects 900–999.
- The event drain encoding.
- The scenario file schema details.
- The graph layout visuals.
- Button fixture design (it must have idle/hover/pressed/success with visible differences and a success event).
