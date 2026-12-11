# vbie P2c — Animation and AI foundations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A designer switches to Animate mode, creates and edits animations in a bottom timeline (tabs, duration, loop, speed, ruler, playhead, keyframe rows), keys any animatable property by editing it at the playhead (canvas tools, design fields, paint colors, ◆ toggles), shapes each segment in a graph editor, and plays or steps through the result. The core also gains the AI foundations: `render_frame` → PNG, a compact `summary` and a generated `command_schema`. A scripted, core-only build of `fixtures/loading-success.vbie.json` joins the P1 conformance suite as the machine check that "a designer builds loading/success".

**Architecture:** `vbie-runtime` gains two additive read APIs (`Instance::value`, `File::animation_index`) and a cheaper `seek`. `vbie-editor-core` gains a *pose* (animation + time) that every draw and geometry/props query accepts, the compound commands `addAnimation`, `deleteAnimation`, `setKeyframe`, `deleteKeyframe`, `moveKeyframe` and `setInterpolation`, the `animations` and `summary` queries, the Animate-mode routing command `keyed`, `render_frame` (through `vbie-raster`) and `command_schema` (through `schemars`). The TS `EditorCore` holds the current pose and passes it to every call, and in Animate mode it wraps every batch in `keyed`, so tools and panels stay unchanged. The editor adds the mode toggle, playback, the timeline, the graph editor and ◆ toggles.

**Tech Stack:** Rust (edition 2024, workspace serde/serde_json/thiserror, wasm-bindgen 0.2), `schemars` `=1.2.3` (new), `vbie-raster` (existing, tiny-skia `png-format`), TypeScript 5.9, React `19.3.1`, Vite `7.3.8`, Vitest `3.2.7`, jsdom `31.0.1`, `@testing-library/react` `16.3.3` (no new npm dependency).

**Spec:** `docs/superpowers/specs/2026-12-09-vbie-p2-design.md` (section "Split", part **P2c — Animation and AI foundations**; also Goals, Commands, Queries, Headless render, Editor UX, Testing, Constraints). Parent spec `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` §7 (editor), §8 (AI agent: tools `get_document_summary`, `render_frame`, JSON-schema tools, draft transactions). Builds on `docs/superpowers/plans/2026-12-09-vbie-p2a-editor-core.md` and `docs/superpowers/plans/2026-12-10-vbie-p2b-drawing-properties.md`; their Contracts and Calls still hold unless changed below. Ledgers: `.superpowers/sdd/2026-12-09-vbie-p2a-editor-core/progress.md`, `.superpowers/sdd/2026-12-10-vbie-p2b-drawing-properties/{progress.md, shared-contracts.md}` (incl. the Controller addendum).

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml`; Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM. Run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.
- Workspace lints apply: `unsafe_code = "forbid"`, clippy `unwrap_used`/`expect_used` deny (allowed in tests). Errors are `thiserror` enums. No panic path reachable from command/query JSON, file bytes, pointer or key input.
- Coverage: `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90` **and** `cargo llvm-cov -p vbie-editor-core --fail-under-lines 90`.
- P1 goldens stay byte-identical: `git status --porcelain fixtures/golden fixtures/golden-img` is empty after every task except Task 6, which only **adds** `golden/loading-success/` and `golden-img/loading-success/` (no existing file changes). Runtime changes are additive: `Instance::new`/`advance`/`draw` output is unchanged.
- ≤ ~400 changed lines per task, excluding `pnpm-lock.yaml`, `Cargo.lock`, generated files (`editor/src/wasm/`), goldens and fixtures (`fixtures/golden*/`, `fixtures/loading-success.*`, `tests/*.json` goldens and the command script); split files beyond ~400 lines.
- Dependencies are exact and published ≥ 2 weeks before 2026-12-12. The only new one is `schemars = { version = "=1.2.3", default-features = false, features = ["derive", "std"] }` in `vbie-editor-core` (2026-10-12). It adds exactly these crates to `Cargo.lock`, all old enough (checked 2026-12-12): `schemars` 1.2.3, `schemars_derive` 1.2.3 (2026-10-12), `dyn-clone` 1.0.20 (2025-07-27), `ref-cast` 1.0.27 and `ref-cast-impl` 1.0.27 (2026-08-19), `serde_derive_internals` 0.30.0 (2026-07-25). Recheck the lockfile diff after `cargo build`; pin down (`cargo update -p <crate> --precise <v>`) any crate newer than 2026-11-28. `vbie-raster` is a path dependency. No new npm dependency.
- Layer rules (`AGENTS.md`, `core/AGENTS.md`): `vbie-editor-core` -> `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`, `vbie-raster` (render_frame), `usvg`, `schemars`. No runtime crate depends on an editor crate: `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm` and `vbie-cli`.
- Editor rules (`editor/AGENTS.md`): React holds only UI state and read-only snapshots; tools and panels change the document only through `editor/src/core/`; no state library, router or UI kit; plain CSS with the variables of `editor/src/app/theme.css`.
- Established rules from the P2a/P2b ledgers. Every new panel and tool keeps them:
  - **`edit(run)` finish-before-mutate:** every UI mutation outside the canvas tools goes through `makeEdit` (`editor/src/app/edit.ts`). Live edits call `finish()` before `begin()`.
  - **LiveEdit:** one field gesture is one `LiveEdit` (`panels/live.ts`; the P2b fix wave in progress moves it to `editor/src/core/live.ts`, so import it from wherever it lives). Builders run after each rollback, so they read the start state. Esc or pointer-cancel rolls back.
  - **Mixed relative delta:** scrubbing a Mixed field applies `clamp(own_i + delta)` per object; typing sets them all.
  - **Drag gate:** while a pointer drag is active only camera actions run (`allowedWhileDragging`), and clipboard events are swallowed.
  - **Editable-target guard:** shortcuts and clipboard ignore editable targets.
  - **`editing` invariant:** non-null only while `tool === 'select'` and `selection === [editing]`.
  - **Selects blur after change:** a native `<select>` blurs itself after a pick, so letter keys go back to the canvas.
  - **Clip source identity:** set a fresh one on every open and new document.
  - **One gesture = one undo step:** keyframe drags, playhead-independent edits, graph handle drags and preset clicks each make one step.
- After any Rust change the editor needs `scripts/build-editor-wasm.sh` before `pnpm --filter @vbie/editor test|exec tsc --noEmit|build`.
- Conventional commits, local only, on `feat/p2-editor`; never push, never commit `.superpowers/`. Commit with `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`. Stage only the task's files: other agents commit in this repo, and the P2b final fix wave may land in parallel. That wave does not change public APIs but may add a shared re-apply helper for tools and LiveEdit, so implementers build on the current code.
- The controller updates `docs/progress/2026-12-09-p2-progress.html` and writes the results page after each task; implementers do not edit them.

## Calls (decisions this plan makes)

1. **Pose.** A pose is `(animation id | none, time)`.
   - `draw`, `render_frame` and the queries `props`, `bounds`, `hitTest`, `inRect`, `snapTargets`, `shape` and `path` take an optional `animation` (an Animation object id) plus `time`. Without `animation` they pose the base values, as today, and `time` is ignored (normalized to 0, so it never forces a re-seek).
   - The preview maps the id to the runtime's index with `File::animation_index(0, id)`.
   - An unknown id → `unknownId`. An object that is not an Animation of the first artboard → the new error `notAnimation`.
   - The instance is re-seeked only when the pose changes.
2. **Draw lists become deltas.** This fixes the P2a carry "seek resends every path and image".
   - `Instance::seek` to another time of the **same** animation keeps the path cache: only animated paths regenerate, and they go out as `UPDATE_PATH`.
   - Switching the animation (or to none) rebuilds the cache, so `DEFINE_PATH` is resent. Images are never resent by a seek.
   - `Preview::draw` stops calling `invalidate_paths()`. The first draw after a preview rebuild (every document change) carries every `DEFINE_PATH`/`DEFINE_IMAGE`; later draws carry only updates.
   - The viewport's `Replayer` already keeps paths and images across lists.
   - `invalidate_paths` keeps its documented meaning (FFI uses it).
   - `render_frame` draws a fresh instance, so its list stands alone.
3. **Runtime additions (additive).**
   - `Instance::value(id, key) -> Option<KeyValue>`: the posed value of a property the model reads (a slot), else `None`.
   - `File::animation_index(artboard, id) -> Option<usize>`: `AnimationDef` gains its object `id`.
   - P1 goldens are untouched, because `new`/`advance`/`draw` do not change.
4. **Where t flows (P2b final review M6).**
   - In TS, `EditorCore` holds the current pose and sends it with `drawList()` and every query above. In the core, `keyed` (Call 7) reads world matrices and local values at its pose for `transform` and `setSize`. So in Animate mode the tools, the panels and their edits act on the pose the designer sees.
   - `copy`, `place`, `group`, `ungroup`, `duplicate` and `paste` keep reading the **base** pose (time 0, no animation). They write base values (P2b Call 7 ceiling: keyframes are not rewritten), and mixing a posed read with a base write would move nodes.
   - TS query methods drop their unused `time` parameters (no caller passes one).
5. **Animatable = the runtime's slots.** `(type, key)` is animatable iff the property kind is Float or Color, the type owns it, and the type is one of `objectId`'s targets (Group, Shape, Image, Rect, Ellipse, Polygon, Star, Vertex, Stroke, SolidColor, LinearGradient, RadialGradient, GradientStop, TrimPath, Dash, DashSegment). One `pub(crate) fn animatable(type_key, key) -> bool` in `keyframe.rs` serves `setKeyframe`, `keyed` and the docs. Two keyframe times are "the same" when `|a − b| ≤ KEY_EPSILON = 1e-4` s, far below a 60 fps frame (16.7 ms).
6. **Animation commands are compound commands** (`keyframe.rs`). Each expands into primitive commands, so `resolve` does the validation and each command is one undo step.
   - `addAnimation { name?, duration, loop?, speed? }`:
     - Creates a parentless Animation (appended) with only the given fields.
     - `duration` must be finite (`nonFinite`) and `> 0` (`badCommand`, `duration must be positive`).
     - `name` defaults to `Animation N` (P2b `next_name`).
     - `created` = `[id]`.
   - `deleteAnimation { id }`:
     - Deletes every interpolator referenced only by the animation's keyframes, then the Animation; `delete` cascades its KeyedProperties and keyframes.
     - A non-Animation → `notAnimation`.
   - `setKeyframe { animationId, id, key, time, value }`:
     - `time` must lie in `[0, duration]`, else `badCommand` with `keyframe time is outside the animation`.
     - A non-animatable `(type, key)` → the new `notAnimatable`. `value` is checked with the target key's own definition (`wrongKind`, `nonFinite`).
     - It finds or creates the KeyedProperty (`objectId`, `property`; appended as the animation's last child), then finds the keyframe at `time` (Call 5 epsilon) or creates one. A float key creates `Keyframe {time, value}`; a color key creates `KeyframeColor {time, colorValue}`; both are appended as last children.
     - An existing keyframe has its value set and keeps its time and interpolation. New keyframes are linear (no `interp`).
     - `created` = `[keyframe id]`, whether new or updated.
   - `deleteKeyframe { ids }`:
     - Ids must be Keyframe/KeyframeColor (`notKeyframe`).
     - Each keyframe's interpolator goes with it unless another keyframe still references it. A KeyedProperty left empty is deleted.
   - `moveKeyframe { ids, delta }`:
     - `delta` must be finite (`nonFinite`, key `delta`). Each listed keyframe's time becomes `clamp(t + delta, 0, duration)`.
     - A keyframe of the same KeyedProperty that is not moved and sits at a destination time is deleted, as in `deleteKeyframe`: the moved key replaces it.
     - When clamping lands two moved keys of one property on the same time, the later one in file order stays.
   - `setInterpolation { ids, interpolation }` (the segment starting at each keyframe):
     - `linear` unsets `interp`.
     - Any other type creates a new parentless interpolator per keyframe, holding only the given parameters, and sets `interp`.
     - The replaced interpolator is deleted when nothing references it any more.
     - Cubic `x1`/`x2` must be within `[0, 1]` (`badCommand`, `cubic x1 and x2 must be within 0 and 1`). Elastic easing is `easeIn`/`easeOut`/`easeInOut` (`wrongKind` otherwise).
     - `created` = `[]`.
   - Renaming an animation and editing its duration, loop or speed are plain `set`s on the Animation. Shrinking the duration leaves later keys in place: the runtime holds the last value.
7. **Animate-mode routing lives in the core, as the command `keyed { animationId, time, commands }`.** Shown as data rather than hidden editor state, so the AI agent sends the same command, sees it in `command_schema`, and gets identical behaviour.
   - Validation up front: the animation (`unknownId`/`notAnimation`), and `time` within `[0, duration]` (`badCommand`, `keyframe time is outside the animation`). A nested `keyed` → `badCommand`, `keyed commands cannot nest`.
   - `set` on an animatable key → `setKeyframe` at `time`.
   - `transform` and `setSize` read the preview posed at `(animation, time)`, for both world matrices and the local `x/y/rotation/scale*/origin*` and geometry `width/height` values (`Instance::value`, falling back to the stored value). Every float they would write becomes a `setKeyframe`.
   - All other commands (create, delete, unset, move, structural and animation commands, non-animatable sets) apply exactly as in Design mode.
   - `created` passes through from the inner commands; routed sets add nothing. The whole batch is one undo step, as any `apply`.
   - In TS, `EditorCore.apply` wraps every non-empty batch in `keyed` while a pose is set, so tools, LiveEdit and panels need no change.
8. **Modes.** `ui.mode: 'design' | 'animate'`, toggled by a Design | Animate segmented control in the toolbar (no key).
   - Design mode: pose `null`; the canvas shows base values; the timeline is hidden.
   - Animate mode: pose `{ animation: ui.animation, time: ui.time }`; a 2 px `#ff8a00` frame is drawn over the canvas cell (`pointer-events: none`); the timeline occupies a 240 px bottom row.
   - Entering Animate mode on a document without animations applies `addAnimation { duration: 1 }` (one undo step) and selects it.
   - After every revision the App prunes: `ui.animation` becomes the first existing animation when missing (or `null`), `ui.time` is clamped to its duration, and `ui.keys` keeps only existing keyframe ids.
9. **Playback and frame keys (P2b final review M7).**
   - Enter or K toggles play in Animate mode. Pen and vertex tools still see Enter first, and play is blocked mid-drag.
   - Playback follows the animation's loop mode and speed. A one-shot stops at its end, and play pressed at the end restarts from 0.
   - The playhead snaps to the 60 fps grid (`snap(t) = round(t·60)/60`).
   - ,/. (by `code`: `Comma`/`Period`) step one frame back or forward.
   - ←/→ keep nudging the selection on the canvas, as in Figma. They step frames only while the timeline has focus: its `keydown` handler stops propagation.
   - This deviates from the spec ("← and → step one frame"), which conflicts with Figma nudging.
   - Any canvas pointer-down and any `edit(run)` pauses playback, so no edit keys a moving playhead.
10. **Timeline.** Bottom panel in Animate mode.
    - Left column, 240 px: animation tabs (click selects; double-click renames inline; `×` deletes with `deleteAnimation`; `+` adds `Animation N`, 1 s), a play button, Duration (s, min 1/60), Loop `<select>` and Speed fields.
    - Right column: ruler and rows, fit to width: `scale = (trackWidth − 2·PAD) / duration` px/s, `PAD = 8` px at both ends.
    - Ruler ticks:
      - the minor step is the smallest of `[1, 2, 5, 10, 15, 30, 60]` frames that is ≥ 8 px apart;
      - majors fall every 60 frames, labelled `Ns`.
    - Playhead: pointer-down or drag on the ruler sets `ui.time` (snapped), with pointer capture; it pauses playback.
    - Rows:
      - One row per KeyedProperty of the selected animation whose `nodeId` is in the selection. All rows show when nothing is selected.
      - The label is the key for a node's own property, else `<objectType> <key>` (e.g. `Rect width`, `SolidColor color`).
      - Keys show as ◆ at `xOf(time)`; a segment line joins consecutive keys.
    - Key selection (`ui.keys`): click selects; ⇧-click toggles; clicking a segment line selects its start key; a click on empty track clears.
    - Dragging a selected ◆ moves every selected key: one `LiveEdit` of `moveKeyframe { ids: keys, delta: snapDelta(grabbed.time, dx / scale) }`, where Esc or pointer-cancel rolls back.
    - With the timeline focused, ⌫/Delete deletes the selected keys (`deleteKeyframe`), ←/→ step frames, and the events do not reach the canvas shortcuts. Otherwise ⌫ deletes nodes, as before.
11. **Graph editor.** Shown at the timeline's right end, 200 px, when at least one selected key starts a segment (has a later key in its property).
    - It shows the first such segment's interpolation. Every edit applies `setInterpolation` to all selected segment starts.
    - A type `<select>` (Linear, Hold, Cubic, Elastic, Spring; blurs after change) applies `linear`, `hold`, cubic ease-in-out `(0.42, 0, 0.58, 1)`, `elastic {}` or `spring {}`.
    - Cubic shows a 160 × 160 SVG curve from (0, 0) to (1, 1), y up, with two draggable handles: x clamped to `[0, 1]`, y to `[-1, 2]`. A handle drag is one `LiveEdit`.
    - Preset buttons: Linear → `linear`; Ease `(0.25, 0.1, 0.25, 1)`; Ease in `(0.42, 0, 1, 1)`; Ease out `(0, 0, 0.58, 1)`; Ease in-out `(0.42, 0, 0.58, 1)`.
    - Elastic shows Amplitude, Period and an Easing `<select>`. Spring shows Mass, Stiffness and Damping (`NumberField`s). Every field change re-sends the full current parameter set.
12. **◆ keyframe toggles** in Animate mode, next to these fields:
    - X → `x`, Y → `y`, ⟳ → `rotation` (on the selected ids);
    - Opacity → `opacity`; Corner radius → the geometry's `cornerRadius`;
    - each fill/stroke solid Color → `color` (SolidColor id); each gradient stop's color and position;
    - stroke thickness; trim start/end/offset; dash offset and the dash/gap lengths.
    - W/H get no ◆: they map to geometry size or scale depending on the selection. Editing them in Animate mode still keys through `setSize`.
    - The state comes from the `animations` snapshot. `key` (filled ◆, accent) means every target has a key at the playhead. `animated` (hollow ◆, accent) means some target is keyed in the animation. `none` (hollow ◆, dim) is everything else.
    - A click on `key` deletes those keys. Any other state sets a key with each target's current posed value (`props` at the pose).
13. **`render_frame(animation?, time, width, height) -> PNG bytes`.**
    - A fresh `Instance` on the preview's `File` is seeked to the pose, drawn with `Viewport { width, height, Fit::Contain }`, replayed by `vbie_raster::render` and encoded by `Pixmap::encode_png()`.
    - It equals `vbie render-png` (and the image goldens) whenever `advance(t·speed)` from a fresh instance equals `seek(t)`, which holds for speed 1 and `t ≤ duration`.
    - Call: **no new direct `png` dependency.** tiny-skia's `png-format` feature, already enabled in `vbie-raster`, uses the `png` crate that `Cargo.lock` already pins at 0.18.1. A second direct pin would only duplicate it. This deviates from the spec's "png crate pinned exactly", but the same crate and version are used.
    - Errors: the new `render` (a size outside `1..=8192`, an encoder failure); `noArtboard`; plus the pose errors.
14. **`summary` query** (`{"query":"summary"}`): compact JSON for LLMs (Contracts).
    - The document as a nested tree from each Artboard, holding stored properties only, inline on each object, with enums by name and floats rounded to 3 decimals.
    - Animations are listed separately as `keys` with `frames` of `[time, value]` or `[time, value, "<interp>"]`.
    - Interpolators read as `hold`, `cubic(x1,y1,x2,y2)`, `elastic(amplitude,period,easing)` or `spring(mass,stiffness,damping)` with defaults filled. Linear is omitted.
    - Image assets read as `{id, mime, bytes: <length>}`, never base64. Orphaned objects are omitted.
15. **`command_schema()` uses `schemars` (`=1.2.3`, derive).**
    - Why: the schema must track the serde attributes exactly (`tag = "op"`, camelCase renames, `deny_unknown_fields`, defaults, untagged `Key`, the new nested `keyed.commands`). A hand-built schema drifts silently on the next command, while a derive cannot.
    - Cost: 6 small crates, a proc-macro at build time, and a few KB of WASM. The runtime WASM is unaffected.
    - Registry enrichment: after generation, the `Key` definition's string branch gets `enum` = all registry type names and property names, sorted.
    - Output: the JSON Schema (2020-12) of `Command`, exported as `vbie_editor_core::command_schema() -> serde_json::Value` and the WASM free function `command_schema()`.
16. **E2E fixture.** `core/crates/vbie-editor-core/tests/loading-success.commands.json` is an array of `{ "commands": [...], "created": [...] }` batches that build the file with core commands only (ids hardcoded; each batch's `created` is asserted).
    - The test writes `fixtures/loading-success.vbie.json` (`write_json`) and `fixtures/loading-success.vbie` (`export_binary`) under `VBIE_UPDATE_GOLDEN=1`, and otherwise compares byte for byte.
    - The fixture joins the draw-list goldens (`vbie-runtime/tests/golden.rs`), the image goldens (`vbie-raster/tests/golden_img.rs`, 200 × 200), and the Web and Flutter conformance suites, so the web, Flutter and raster renderers must agree. The galleries list it automatically.

## Contracts (shared by every task)

### Command JSON additions (`apply` takes a JSON array; P2a/P2b commands unchanged)

```jsonc
{ "op": "addAnimation", "name": "Spin" /*opt*/, "duration": 1, "loop": "oneShot" | "loop" | "pingPong" /*opt*/, "speed": 1 /*opt*/ }  // T2 → created [id]
{ "op": "deleteAnimation", "id": 6 }                                                                          // T2
{ "op": "setKeyframe", "animationId": 6, "id": 2, "key": "x", "time": 0.5, "value": 150 | "#FFFF0000" }        // T2 → created [keyframe id]
{ "op": "deleteKeyframe", "ids": [9, 12] }                                                                     // T2
{ "op": "moveKeyframe", "ids": [9, 12], "delta": 0.25 }                                                        // T3
{ "op": "setInterpolation", "ids": [9], "interpolation": Interpolation }                                       // T3
{ "op": "keyed", "animationId": 6, "time": 0.5, "commands": [Command…] }                                       // T4
// Interpolation (also the `animations` query output, where elastic/spring list every parameter, defaults filled)
{ "type": "linear" } | { "type": "hold" } | { "type": "cubic", "x1": 0.42, "y1": 0, "x2": 0.58, "y2": 1 }
| { "type": "elastic", "amplitude": 1 /*opt*/, "period": 0.3 /*opt*/, "easing": "easeOut" /*opt*/ }
| { "type": "spring", "mass": 1 /*opt*/, "stiffness": 100 /*opt*/, "damping": 10 /*opt*/ }
```

### Query JSON additions

| query | result |
|---|---|
| `props`, `bounds`, `hitTest`, `inRect`, `snapTargets`, `shape`, `path` + `"animation": 6, "time": 0.5` (T1; `props`/`shape`/`path` gain `time`) | as before, at the pose. `props` reports the posed value of animatable props; its `animated` means "keyed in this animation" when `animation` is given, else "keyed in any animation" (P2a) |
| `{"query":"animations"}` (T2) | `[AnimationInfo…]` in file order, below |
| `{"query":"summary"}` (T5) | `Summary`, below |

```jsonc
// AnimationInfo — bounce.vbie.json
{ "id": 6, "name": "Bounce", "duration": 1, "loop": "pingPong", "speed": 1,
  "properties": [   // KeyedProperties in file order
    { "id": 8, "objectId": 2, "nodeId": 2 /* nearest Group/Shape/Image at or above objectId; null if none */, "objectType": "Shape", "key": "y",
      "keyframes": [  // sorted by time, ties in file order
        { "id": 9, "time": 0, "value": 40, "interpolation": { "type": "cubic", "x1": 0.42, "y1": 0, "x2": 0.58, "y2": 1 } },
        { "id": 10, "time": 1, "value": 160, "interpolation": { "type": "linear" } } ] },   // color keys: "value": "#AARRGGBB"
    { "id": 11, "objectId": 2, "nodeId": 2, "objectType": "Shape", "key": "rotation", "keyframes": [ … ] } ] }

// Summary — bounce.vbie.json (key order irrelevant; compared as serde_json::Value)
{ "artboards": [ { "id": 1, "type": "Artboard", "name": "Main", "width": 200, "height": 200, "children": [
    { "id": 2, "type": "Shape", "name": "Box", "x": 100, "y": 40, "children": [
      { "id": 3, "type": "Rect", "width": 100, "height": 50 },
      { "id": 4, "type": "Fill", "children": [ { "id": 5, "type": "SolidColor", "color": "#FF3B5BDB" } ] } ] } ] } ],
  "animations": [ { "id": 6, "name": "Bounce", "duration": 1, "loop": "pingPong", "keys": [
    { "object": 2, "property": "y", "frames": [ [0, 40, "cubic(0.42,0,0.58,1)"], [1, 160] ] },
    { "object": 2, "property": "rotation", "frames": [ [0, 0], [1, 3.142] ] } ] } ] }
// "assets": [ { "id": 7, "mime": "png", "bytes": 68 } ] only when ImageAssets exist; "children" omitted when empty.
```

### Errors (new `EditError` variants)

| variant | `code()` | Display |
|---|---|---|
| `NotAnimation(u32)` (T1) | `notAnimation` | `object {0} is not an animation of the first artboard` |
| `NotAnimatable { type_name: &'static str, key: &'static str }` (T2) | `notAnimatable` | `{type_name} property {key:?} cannot be animated` |
| `NotKeyframe(u32)` (T2) | `notKeyframe` | `object {0} is not a keyframe` |
| `Render(String)` (T5) | `render` | `cannot render: {0}` (size text: `size {w}x{h} is outside 1..=8192`) |

### Rust API additions

```rust
// vbie-runtime (T1)
impl Instance { pub fn value(&self, id: u32, key: u16) -> Option<vbie_runtime::animation::KeyValue>; }
impl File { pub fn animation_index(&self, artboard: usize, id: u32) -> Option<usize>; }

// vbie-editor-core
// preview.rs (T1): runtime index; time is 0 when animation is None
pub(crate) struct Pose { pub animation: Option<usize>, pub time: f32 }
impl Preview {
    pub(crate) fn pose(&mut self, doc: &EditDocument, animation: Option<u32>, time: f32) -> Result<Pose, EditError>;
    pub(crate) fn instance(&mut self, doc: &Document, pose: Pose) -> Option<&mut Instance>;
}
impl Editor {
    pub fn draw(&mut self, animation: Option<u32>, time: f32) -> Result<usize, EditError>;                            // T1
    pub fn render_frame(&mut self, animation: Option<u32>, time: f32, width: u32, height: u32) -> Result<Vec<u8>, EditError>; // T5
}
pub fn command_schema() -> serde_json::Value;                                                                       // T5
// query.rs (T1): posed value for animatable float/color props when `inst` is given, else value_json
pub(crate) fn posed_json(o: &Object, key: u16, inst: Option<&Instance>) -> serde_json::Value;
// transform.rs / size.rs (T4): local values come from `base` (float_or_default in Design mode)
pub(crate) type Base<'a> = &'a dyn Fn(&Object, u16) -> f32;
pub(crate) fn expand(doc, nodes, ids, m, base: Base) -> Result<Vec<Resolved>, EditError>;   // transform
pub(crate) fn changes(o, r, pure, base: Base) -> Result<Vec<(u16, f32)>, EditError>;
// keyframe.rs (T2)
pub(crate) const KEY_EPSILON: f32 = 1e-4;
pub(crate) fn animatable(type_key: u16, key: u16) -> bool;

// command.rs — Command gains (all derive JsonSchema from T5 on)
AddAnimation { #[serde(default)] name: Option<String>, duration: f32, #[serde(rename = "loop", default)] loop_mode: Option<String>, #[serde(default)] speed: Option<f32> },
DeleteAnimation { id: u32 },
SetKeyframe { #[serde(rename = "animationId")] animation_id: u32, id: u32, key: Key, time: f32, value: serde_json::Value },
DeleteKeyframe { ids: Vec<u32> },
MoveKeyframe { ids: Vec<u32>, delta: f32 },
SetInterpolation { ids: Vec<u32>, interpolation: Interpolation },
Keyed { #[serde(rename = "animationId")] animation_id: u32, time: f32, commands: Vec<Command> },
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Interpolation { Linear, Hold, Cubic { x1: f32, y1: f32, x2: f32, y2: f32 },
    Elastic { #[serde(default)] amplitude: Option<f32>, #[serde(default)] period: Option<f32>, #[serde(default)] easing: Option<String> },
    Spring { #[serde(default)] mass: Option<f32>, #[serde(default)] stiffness: Option<f32>, #[serde(default)] damping: Option<f32> } }
// Query gains: Animations, Summary; animation/time fields per the table above.
```

### WASM API (T7)

```rust
pub fn draw(&mut self, animation: Option<u32>, time: f32) -> Result<usize, JsError>;   // replaces draw(time)
pub fn render_frame(&mut self, animation: Option<u32>, time: f32, width: u32, height: u32) -> Result<Vec<u8>, JsError>;
#[wasm_bindgen] pub fn command_schema() -> String;   // free function
// `animations` and `summary` go through query(); `keyed` and the animation commands through apply().
```

### TS API (`editor/src/core/`, T7)

```ts
// types.ts
export type LoopMode = 'oneShot' | 'loop' | 'pingPong';
export type Interpolation =
  | { type: 'linear' } | { type: 'hold' }
  | { type: 'cubic'; x1: number; y1: number; x2: number; y2: number }
  | { type: 'elastic'; amplitude?: number; period?: number; easing?: 'easeIn' | 'easeOut' | 'easeInOut' }
  | { type: 'spring'; mass?: number; stiffness?: number; damping?: number };
export interface KeyframeInfo { id: number; time: number; value: number | string; interpolation: Interpolation }
export interface KeyedInfo { id: number; objectId: number; nodeId: number | null; objectType: string; key: string; keyframes: KeyframeInfo[] }
export interface AnimationInfo { id: number; name: string; duration: number; loop: LoopMode; speed: number; properties: KeyedInfo[] }
export interface Pose { animation: number; time: number }
export type Command = /* P2b union */
  | { op: 'addAnimation'; name?: string; duration: number; loop?: LoopMode; speed?: number }
  | { op: 'deleteAnimation'; id: number }
  | { op: 'setKeyframe'; animationId: number; id: number; key: string | number; time: number; value: number | string }
  | { op: 'deleteKeyframe'; ids: number[] }
  | { op: 'moveKeyframe'; ids: number[]; delta: number }
  | { op: 'setInterpolation'; ids: number[]; interpolation: Interpolation }
  | { op: 'keyed'; animationId: number; time: number; commands: Command[] };

// editor-core.ts — EditorCore gains / changes
get pose(): Pose | null;
setPose(p: Pose | null): void;      // no-op when equal; else stores it and notifies subscribers (redraw, panels re-query)
apply(cmds: Command[]): number[];   // with a pose and cmds non-empty: sends [{ op: 'keyed', animationId, time, commands: cmds }]
drawList(): Uint8Array;             // at the pose (was drawList(time))
bounds(ids), hitTest(x, y, tolerance), inRect(rect), snapTargets(exclude), props(ids), shape(id), path(id)  // send the pose; no time params
animations(): AnimationInfo[];
summary(): Record<string, unknown>;
renderFrame(width: number, height: number, pose?: Pose | null): Uint8Array;   // PNG; default this.pose
export function commandSchema(): Record<string, unknown>;                     // module-level, needs the WASM module initialized
```

### TS UI contracts (final shape; the owning task adds each piece)

```ts
// store/ui.ts (T8)
export type Mode = 'design' | 'animate';
export interface UiState { /* P2b fields */ mode: Mode; animation: number | null; time: number; playing: boolean; keys: number[] }
// initial: mode 'design', animation null, time 0, playing false, keys []
// app/animate.ts (T8)
export const FPS = 60;
export function snap(t: number): number;                                    // round(t·60)/60
export function stepFrame(time: number, frames: number, duration: number): number;  // clamp(snap(time) + frames/60, 0, duration)
export function poseOf(s: UiState): Pose | null;
export function pruneAnimation(ui: Store<UiState>, anims: AnimationInfo[]): void;   // Call 8
// app/playback.ts (T8)
export interface Clock { time: number; dir: 1 | -1 }
export function advance(c: Clock, dt: number, a: Pick<AnimationInfo, 'duration' | 'loop' | 'speed'>): Clock & { done: boolean };
export function startPlayback(ui: Store<UiState>, anim: () => AnimationInfo | undefined): () => void; // rAF loop while ui.playing; returns stop
// app/shortcuts.ts — Action gains 'play' (Enter, k) | 'prevFrame' (code Comma) | 'nextFrame' (code Period); none allowed while dragging
// panels/timeline.ts (T9–T10)
export const PAD = 8;
export function xOf(t: number, scale: number): number;                       // PAD + t·scale
export function timeOf(x: number, scale: number, duration: number): number;  // clamp(snap((x − PAD)/scale), 0, duration)
export function ticks(duration: number, scale: number): { frame: number; major: boolean }[];
export interface Row { id: number; label: string; keys: { id: number; time: number }[] }
export function rows(anim: AnimationInfo, nodes: ReadonlySet<number>): Row[];  // T10
export function snapDelta(grabbed: number, raw: number): number;              // T10: snap(grabbed + raw) − grabbed
export function keysAt(anim: AnimationInfo, ids: number[], key: string, time: number): number[]; // T10
// panels/graph.ts (T11)
export const PRESETS: { label: string; interpolation: Interpolation }[];
export function segmentStarts(anim: AnimationInfo, keys: number[]): KeyframeInfo[];
export function dragHandle(c: Extract<Interpolation, { type: 'cubic' }>, which: 1 | 2, p: [number, number]): Extract<Interpolation, { type: 'cubic' }>;
export function curvePath(c: Extract<Interpolation, { type: 'cubic' }>, size: number): string;
// panels/keys.ts (T12)
export type KeyState = 'none' | 'animated' | 'key';
export interface KeyContext { animation: AnimationInfo; time: number }
export function keyState(k: KeyContext, ids: number[], key: string): KeyState;
export function toggleKey(k: KeyContext, ids: number[], key: string, value: (id: number) => number | string | null): Command[];
```

Colors: accent `#0d99ff`, Animate frame `#ff8a00`, playhead `#ff8a00`.

## Review Focus

1. Undo or another edit removes the selected animation, or shrinks its duration below the playhead, while Animate mode is on. The pose must never point at a missing animation or past its end: the next draw, query or `keyed` would fail with `unknownId` or `outside the animation`. Covered by T8 `prune_animation_after_undo` and the T8 App test `undo_of_the_first_animation_leaves_a_clean_pose`.
2. Dragging keyframes onto each other or past either end must merge and clamp, never leave two keys at one time or a key outside `[0, duration]`, and the document must still validate. Covered by T3 `move_keyframe_shifts_clamps_and_replaces`.
3. A canvas drag in Animate mode on a node whose parent is animated, or that is itself rotated at the playhead, must move it exactly as the pointer moves on screen. Covered by T4 `keyed_transform_moves_what_the_designer_sees` and `keyed_set_size_scales_the_posed_box`.
4. Playback running while the designer drags a node, scrubs a field or presses Enter in a pen session must not key a moving playhead or hijack the pen. Covered by T8 `edit_pauses_playback`, `play_is_blocked_while_dragging` and the T8 viewport test `pointer_down_pauses_playback`.
5. ⌫ with keyframes selected must delete keys only when the timeline has focus, and nodes otherwise. ←/→ must not both step a frame and nudge. Covered by T10 `delete_and_arrows_stay_in_the_timeline`.

---

## File Structure

```
core/crates/vbie-runtime/src/{instance.rs, file.rs, model/artboard.rs, build/anim.rs}, tests/instance.rs                                     # T1
core/crates/vbie-editor-core/src/{preview.rs, editor.rs, query.rs, inspect.rs, error.rs}, tests/{pose.rs, query.rs}, crates/vbie-editor-wasm/src/lib.rs (draw call only)  # T1
core/crates/vbie-editor-core/src/{keyframe.rs, animations.rs, command.rs, compound.rs, error.rs, query.rs, lib.rs}, tests/animation.rs     # T2
core/crates/vbie-editor-core/src/{keyframe.rs, command.rs, compound.rs}, tests/animation.rs                                                 # T3
core/crates/vbie-editor-core/src/{keyed.rs, editor.rs, transform.rs, size.rs, place.rs, command.rs}, tests/keyed.rs                        # T4
core/crates/vbie-editor-core/{Cargo.toml, src/render.rs, src/summary.rs, src/schema.rs, src/command.rs, src/query.rs, src/error.rs, src/lib.rs, tests/ai.rs}, core/Cargo.lock  # T5
core/crates/vbie-editor-core/tests/{loading_success.rs, loading-success.commands.json}, fixtures/loading-success.{vbie.json,vbie}, fixtures/golden{,-img}/loading-success/, core/crates/vbie-runtime/tests/golden.rs, core/crates/vbie-raster/tests/golden_img.rs, runtimes/web/test/{decode,conformance}.test.ts, fixtures/README.md  # T6
core/crates/vbie-editor-wasm/src/lib.rs, editor/src/core/{types.ts, editor-core.ts}, editor/src/viewport/Viewport.tsx, editor/test/editor-core.test.ts, AGENTS.md, core/AGENTS.md  # T7
editor/src/{store/ui.ts, app/animate.ts, app/playback.ts, app/shortcuts.ts, app/Toolbar.tsx, app/App.tsx, app/edit.ts, app/theme.css, viewport/Viewport.tsx}, editor/test/{animate.test.ts, playback.test.ts, shortcuts.test.ts, toolbar.test.tsx, edit.test.ts, app.test.tsx, viewport.test.tsx}, editor/AGENTS.md  # T8
editor/src/{panels/timeline.ts, panels/Timeline.tsx, app/App.tsx, app/theme.css}, editor/test/{timeline-model.test.ts, timeline.test.tsx}   # T9
editor/src/{panels/timeline.ts, panels/TimelineRows.tsx, panels/Timeline.tsx, app/theme.css}, editor/test/{timeline-model.test.ts, timeline-rows.test.tsx}  # T10
editor/src/{panels/graph.ts, panels/GraphEditor.tsx, panels/Timeline.tsx, app/theme.css}, editor/test/{graph.test.ts, graph-editor.test.tsx}  # T11
editor/src/{panels/keys.ts, panels/KeyToggle.tsx, panels/DesignPanel.tsx, panels/PaintSection.tsx, panels/EffectsSection.tsx, app/App.tsx, app/theme.css}, editor/test/{keys.test.ts, design-panel.test.tsx}, docs/adr/0006-editor.md, editor/AGENTS.md  # T12
```

---

### Task 1: Pose in the runtime and the preview; posed queries; delta draw lists

**Files:**
- Modify: `core/crates/vbie-runtime/src/{instance.rs, file.rs, model/artboard.rs, build/anim.rs}`, `core/crates/vbie-runtime/tests/instance.rs`
- Modify: `core/crates/vbie-editor-core/src/{preview.rs, editor.rs, query.rs, inspect.rs, error.rs}`, `core/crates/vbie-editor-core/tests/query.rs`
- Create: `core/crates/vbie-editor-core/tests/pose.rs`
- Modify: `core/crates/vbie-editor-wasm/src/lib.rs` (only `self.0.draw(None, time).unwrap_or_default()`; T7 exposes the pose)

**Interfaces:**
- Produces: `Instance::value`, `File::animation_index`, `Pose`, `Preview::{pose, instance}`, `Editor::draw(animation, time)`, `posed_json`, `EditError::NotAnimation`, and the `animation`/`time` query fields (Contracts; Calls 1–4).
- `Instance::seek(animation, time)`:
  - when `animation` equals the current one, it keeps `paths` and `images_sent` and regenerates through `apply_animation`;
  - otherwise it rebuilds `paths` and keeps `images_sent`.
- `Preview::draw` no longer calls `invalidate_paths()` (Call 2). Update its `ponytail:` note: images are resent only after a rebuild, and the upgrade path is keeping `images_sent` across rebuilds when assets are unchanged.
- `apply_one` (`transform`/`place`/`setSize`) and `copy` call `instance(doc, Pose { animation: None, time: 0.0 })` (T4 adds the keyed pose).
- `props`: with `animation`, each animatable prop's value comes from `posed_json` and `animated` means "keyed in this animation". `shape` and `path` use `posed_json` for every float/color they report.

- [ ] **Step 1: Write failing tests**
  - `vbie-runtime/tests/instance.rs`:
    - `value_reads_the_posed_slot`: bounce, `seek(Some(0), 0.5)`:
      - `value(2, Y)` is a Float within 1e-3 of 100, and `value(2, ROTATION)` within 1e-3 of 1.5707964;
      - `value(5, COLOR) == Some(Color(0xFF3B5BDB))`;
      - `value(2, NAME)`, `value(99, X)` → `None`;
      - after `seek(None, 0.5)`, `value(2, Y)` is 40.
    - `animation_index_maps_ids`: bounce `animation_index(0, 6) == Some(0)`, `(0, 2) == None`, `(1, 6) == None`; kitchen-sink `(0, 209) == Some(0)`.
    - `seek_within_an_animation_sends_only_updates`: kitchen-sink, first draw has `DefineImage` and `DefinePath`. Then `seek(Some(0), 0.25)` and draw: no `DefineImage`, no `DefinePath`, and the `UpdatePath` ids include 35 and 36. Then `seek(None, 0.0)` and draw: `DefinePath` present, `DefineImage` absent.
  - `vbie-editor-core/tests/pose.rs`:
    - `props_report_the_posed_value`: bounce `props [2] animation 6 time 0.5`:
      - `y` = `{value ≈ 100, mixed false, animated true}`, `rotation.value` ≈ 1.5708, `x` = `{value 100, animated false}`;
      - without `animation`: `y.value` 40, `animated` true.
    - `geometry_queries_take_the_pose`: bounce `bounds [2] animation 6 time 0.5` → aabb ≈ `[75, 50, 50, 100]`. `hitTest x 100 y 140 animation 6 time 0.5` → `[2]`; the same point without `animation` → `null`.
    - `shape_reports_posed_colors`: bounce plus `create KeyedProperty {parentId 6, objectId 5, property "color"}` with nested children `KeyframeColor {time 0, colorValue "#FF000000"}` and `{time 1, colorValue "#FFFFFFFF"}`. Then `shape 2 animation 6 time 0.5` → `fills[0].paint.color == "#FF808080"`, and without `animation` → `"#FF3B5BDB"`.
    - `pose_errors`: `props [2] animation 99` → `unknownId`; `animation 2` → `notAnimation`, Display `object 2 is not an animation of the first artboard`.
    - `draws_are_deltas_after_the_first` (Call 2), on kitchen-sink:
      - `draw(Some(209), 0.0)` has `DefineImage` and `DefinePath`;
      - `draw(Some(209), 0.25)` has neither and has `UpdatePath`;
      - the same pose again has no `DefinePath`/`UpdatePath`;
      - after `apply [set 2 name "N"]`, the next draw has `DefinePath` and `DefineImage` again.
  - `tests/query.rs` `draw_matches_the_runtime_golden`: the first `draw(None, 0.0)` equals `golden/<name>/t0000.bin`; the second decodes to the golden's commands without `DefinePath`/`DefineImage` (replaces "a second draw still stands alone").
- [ ] **Step 2:** `cargo test -p vbie-runtime -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Calls 1–4.
- [ ] **Step 4: Verify** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, both coverage commands → PASS; `git status --porcelain fixtures/golden fixtures/golden-img` empty; `scripts/build-editor-wasm.sh && pnpm --filter @vbie/editor test` → PASS (TS still calls `draw(time)` until T7).
- [ ] **Step 5: Commit** `feat(editor-core): pose draws and queries at an animation time, send delta draw lists` (+ Co-Authored-By line).

---

### Task 2: `animations` query, `addAnimation`, `deleteAnimation`, `setKeyframe`, `deleteKeyframe`

**Files:**
- Create: `core/crates/vbie-editor-core/src/{keyframe.rs, animations.rs}`, `core/crates/vbie-editor-core/tests/animation.rs`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, compound.rs, error.rs, query.rs, lib.rs}`

**Interfaces:**
- Consumes: `compound::expand`/`Expansion`, `next_name` (P2b T1); `delete`'s cascade (required references delete their holder; optional ones are unset).
- Produces: `Command::{AddAnimation, DeleteAnimation, SetKeyframe, DeleteKeyframe}`, `Interpolation` (type only; used by T3), `Query::Animations`, `EditError::{NotAnimatable, NotKeyframe}`, `animatable`, `KEY_EPSILON` (Contracts; Calls 5–6).
- `keyframe.rs`: one expansion fn per command, each returning `Expansion`. Plus `pub(crate) fn interpolation_of(doc: &EditDocument, keyframe: &Object) -> Interpolation`, used by `animations.rs` and T5's summary.
- `animations.rs`: `pub(crate) fn animations(doc: &EditDocument) -> serde_json::Value` (Contracts format).

- [ ] **Step 1: Write failing tests** (`tests/animation.rs`, JSON compared as `serde_json::Value`, floats within 1e-3; every successful command is one undo step, and `undo()` restores the opened document exactly)
  - `animations_query_lists_properties_and_keys`:
    - bounce → exactly the Contracts `AnimationInfo` array (rotation key 13 value 3.1415927, linear);
    - `Editor::new()` → `[]`;
    - over all keyframes of `animation.vbie.json`, the interpolations include `{"type":"hold"}`, `{"type":"elastic","amplitude":1.2,"period":0.4,"easing":"easeIn"}`, `{"type":"elastic","amplitude":1,"period":0.3,"easing":"easeOut"}` and `{"type":"spring","mass":1,"stiffness":120,"damping":8}`.
  - `add_and_delete_animation`:
    - `Editor::new()` + `addAnimation duration 2 loop "loop"` → `[2]`; object 2 is an Animation whose stored props are exactly name `Animation 1`, duration 2, loop `loop`. A second `addAnimation duration 1` is named `Animation 2`.
    - `duration 0` → `badCommand`, Display `bad command: duration must be positive`; `loop "spin"` → `wrongKind`.
    - Bounce `deleteAnimation 6` → remaining ids `[1, 2, 3, 4, 5]` (interpolator 7 gone too). `deleteAnimation 2` → `notAnimation`.
  - `set_keyframe_creates_and_updates`, on bounce:
    - `setKeyframe animationId 6 id 2 key "x" time 0.5 value 150` → `[15]`: KeyedProperty 14 `{parentId 6, objectId 2, property "x"}`, Keyframe 15 `{parentId 14, time 0.5, value 150}`, and Shape 2's stored `x` still 100.
    - `key "y" time 1.00005 value 180` → `[10]`, keyframe 10 value 180, no new object.
    - `id 5 key "color" time 0 value "#FFFF0000"` → a `KeyframeColor` with `colorValue "#FFFF0000"`.
  - `set_keyframe_errors`:
    - `key "name"` on 2 → `notAnimatable`, Display `Shape property "name" cannot be animated`; `id 6 key "duration"` → `notAnimatable`.
    - `time 1.5` and `time -0.1` → `badCommand`, Display `bad command: keyframe time is outside the animation`.
    - `value "abc"` on x → `wrongKind`; `value 1e39` → `nonFinite`.
    - `animationId 2` → `notAnimation`; `id 99` → `unknownId`.
  - `delete_keyframe_cleans_up`, on bounce:
    - `deleteKeyframe [9]` → 9 and 7 gone, 8 keeps `[10]`; `deleteKeyframe [12, 13]` → 11 gone.
    - After `set id 12 key "interp" value 7`, `deleteKeyframe [9]` keeps 7.
    - `deleteKeyframe [2]` → `notKeyframe`, Display `object 2 is not a keyframe`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test animation` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Calls 5–6.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): add animations, keyframes and the animations query` (+ Co-Authored-By line).

---

### Task 3: `moveKeyframe` and `setInterpolation`

**Files:**
- Modify: `core/crates/vbie-editor-core/src/{keyframe.rs, command.rs, compound.rs}`, `core/crates/vbie-editor-core/tests/animation.rs`

**Interfaces:**
- Consumes: T2's keyframe helpers and the `deleteKeyframe` expansion (reused for replaced keys and orphaned interpolators).
- Produces: `Command::{MoveKeyframe, SetInterpolation}` (Contracts; Call 6).

- [ ] **Step 1: Write failing tests** (`tests/animation.rs`)
  - `move_keyframe_shifts_clamps_and_replaces` (Review Focus 2), each case on a fresh bounce:
    - `moveKeyframe [9] delta 0.25` → 9 time 0.25; `[9] delta -5` → 0; `[10] delta 5` → 1.
    - `[10] delta -1` → 10 time 0, 9 and 7 deleted, and the commit validates.
    - `[9, 12] delta 0.5` → both 0.5.
    - `[9, 10] delta 5` → only 10 remains, at time 1.
    - `delta 1e39` → `nonFinite`, Display `property "delta" must be a finite number`; `[2]` → `notKeyframe`.
    - Each success is one undo step.
  - `set_interpolation_replaces_per_keyframe`, on bounce:
    - `setInterpolation [12] {type hold}` → `[]` created; 12's `interp` is a new parentless `HoldInterpolator`.
    - `[9] {type linear}` → 9 has no `interp`; 7 deleted.
    - `[9, 12] {type cubic, x1 0.25, y1 0.1, x2 0.25, y2 1}` → two distinct new CubicInterpolators, each referenced once; the hold interpolator is deleted.
    - `[10] {type elastic, amplitude 1.5}` → an ElasticInterpolator whose only stored param is `amplitude`; `[10] {type spring}` → a SpringInterpolator with no params, and the elastic one is deleted.
    - `animations` reports `{"type":"spring","mass":1,"stiffness":100,"damping":10}` for 10.
    - Errors: `cubic x1 1.5` → `badCommand`, Display `bad command: cubic x1 and x2 must be within 0 and 1`; `{"type":"bounce"}` → `badCommand`; `elastic easing "wobble"` → `wrongKind`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test animation` → FAIL.
- [ ] **Step 3: Implement** per Call 6.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): move keyframes and set segment interpolation` (+ Co-Authored-By line).

---

### Task 4: Animate-mode routing — the `keyed` command

**Files:**
- Create: `core/crates/vbie-editor-core/src/keyed.rs`, `core/crates/vbie-editor-core/tests/keyed.rs`
- Modify: `core/crates/vbie-editor-core/src/{editor.rs, transform.rs, size.rs, place.rs, command.rs}`

**Interfaces:**
- Consumes: `Preview::{pose, instance}`, `Instance::value` (T1); `animatable`, the `setKeyframe` expansion (T2).
- Produces: `Command::Keyed`; `transform::{expand, changes}` and `size::expand` take `base: Base` (Contracts; Call 7). `place.rs` and Design-mode callers pass `&float_or_default`, so existing tests stay green unchanged.
- `apply_one` gains a `key: Option<KeyAt>` parameter (`pub(crate) struct KeyAt { animation: u32, pose: Pose, time: f32 }`).
  - `Keyed` validates, then applies each inner command with `Some(KeyAt)`.
  - With `Some`: a `set` on an animatable key becomes `SetKeyframe`. `transform`/`setSize` take nodes and `base` from the instance at `KeyAt.pose` (marking the preview dirty first when the batch already has records, as today). The `Resolved::Put` floats from `transform` become `SetKeyframe`s, and `setSize`'s expansion recurses with the same `key`.
  - Every other compound expands with `None`.

- [ ] **Step 1: Write failing tests** (`tests/keyed.rs`; every success is one undo step restoring the document exactly)
  - `keyed_set_routes_animatable_keys`: bounce, `keyed animationId 6 time 0.5 [set 2 x 150, set 2 name "Moved", set 3 width 80]`. Result:
    - a KeyedProperty `(2, x)` with one key `0.5 → 150` and a KeyedProperty `(3, width)` with `0.5 → 80`;
    - stored `name` `Moved`; stored `x` 100 and `width` 100 unchanged.
  - `keyed_transform_updates_the_key_at_the_playhead`: bounce `keyed 6 time 1 [transform [2] [1,0,0,1,0,20]]` → keyframe 10 value 180, stored `y` 40, object count unchanged.
  - `keyed_transform_moves_what_the_designer_sees` (Review Focus 3):
    - Setup: groups + `addAnimation duration 1` → `[41]`; `setKeyframe 41 id 8 rotation` at time 0 value 0 and time 1 value 1.5707964.
    - `b0 = bounds [9] animation 41 time 0.5`; then `keyed 41 time 0.5 [transform [9] [1,0,0,1,10,0]]`.
    - `bounds [9] animation 41 time 0.5` aabb = b0 aabb + `(10, 0, 0, 0)` (1e-3); Shape 9 stores no `x`/`y`.
  - `keyed_set_size_scales_the_posed_box` (Review Focus 3): bounce `keyed 6 time 0.5 [setSize [2] width 120]` →
    - KeyedProperty `(3, width)` key `0.5 → 120`; the y property 8 gains a key `0.5 → 110`;
    - stored Rect width 100 and y 40 unchanged;
    - `bounds [2] animation 6 time 0.5` obb width 120.
  - `keyed_passes_structure_through_and_validates`:
    - bounce `keyed 6 time 0.5 [addShape parentId 1 kind rect rect [0,0,10,10]]` → `[14]`, with no new KeyedProperty.
    - A nested `keyed` → `badCommand`, Display `bad command: keyed commands cannot nest`.
    - `animationId 99` → `unknownId`; `time 2` → `badCommand`, Display `bad command: keyframe time is outside the animation`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test keyed` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Call 7.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): key animatable edits at the playhead with the keyed command` (+ Co-Authored-By line).

---

### Task 5: AI foundations — `render_frame`, `summary`, `command_schema`

**Files:**
- Create: `core/crates/vbie-editor-core/src/{render.rs, summary.rs, schema.rs}`, `core/crates/vbie-editor-core/tests/ai.rs`
- Modify: `core/crates/vbie-editor-core/{Cargo.toml, src/command.rs, src/query.rs, src/error.rs, src/lib.rs}`, `core/Cargo.lock`

**Interfaces:**
- Consumes: `Preview::pose` (T1); `interpolation_of` (T2).
- Produces: `Editor::render_frame`, `Query::Summary`, `command_schema()`, `EditError::Render` (Contracts; Calls 13–15).
- Cargo: `vbie-raster = { path = "../vbie-raster" }` and `schemars = { version = "=1.2.3", default-features = false, features = ["derive", "std"] }`. Every `Command` payload type derives `schemars::JsonSchema`. Check the lockfile per Global Constraints.
- `Preview` keeps the `Arc<File>` it builds, and `render.rs` makes the fresh instance from it.

- [ ] **Step 1: Write failing tests** (`tests/ai.rs`)
  - `render_frame_matches_the_image_goldens`:
    - bounce `render_frame(Some(6), 0.5, 200, 200)` starts with `[0x89, b'P', b'N', b'G']`, and its decoded pixels (`vbie_raster::Pixmap::decode_png`) equal `fixtures/golden-img/bounce/t0500.png`'s;
    - images `render_frame(Some(20), 0.25, 320, 160)` equals `images/t0250.png`;
    - calling it twice in a row gives identical bytes, and a following `draw` is unaffected (still a delta).
  - `render_frame_errors`:
    - width 0 → code `render`, Display `cannot render: size 0x200 is outside 1..=8192`;
    - a document with no artboard → `noArtboard`;
    - `Some(2)` on bounce → `notAnimation`.
  - `summary_is_compact`:
    - bounce `summary` → exactly the Contracts `Summary`;
    - images `summary` has an `assets` entry per ImageAsset with integer `bytes` and no base64 string anywhere (`!text.contains("iVBOR")`).
  - `command_schema_covers_every_command`: walk `command_schema()` and collect every string under `properties.op.const` (or a one-value `properties.op.enum`). It equals the set `{create, delete, set, unset, move, transform, addShape, addPath, place, group, ungroup, duplicate, paste, setSize, addAnimation, deleteAnimation, setKeyframe, deleteKeyframe, moveKeyframe, setInterpolation, keyed}`. Some string `enum` in the schema contains both `"Shape"` and `"cornerRadius"`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test ai` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Calls 13–15.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, both coverage commands → PASS; `cargo tree -i vbie-editor-core --workspace -e normal` per Global Constraints; `scripts/build-editor-wasm.sh` succeeds; record the editor WASM size in the report.
- [ ] **Step 5: Commit** `feat(editor-core): render frames to PNG, summarize documents and generate the command schema` (+ Co-Authored-By line).

---

### Task 6: Loading/success end-to-end fixture and conformance goldens

**Files:**
- Create: `core/crates/vbie-editor-core/tests/{loading_success.rs, loading-success.commands.json}`, `fixtures/loading-success.vbie.json`, `fixtures/loading-success.vbie`, `fixtures/golden/loading-success/*`, `fixtures/golden-img/loading-success/*` (generated)
- Modify: `core/crates/vbie-runtime/tests/golden.rs` (`FIXTURES` += `"loading-success"`), `core/crates/vbie-raster/tests/golden_img.rs` (`SIZES` += `("loading-success", 200, 200)`), `runtimes/web/test/decode.test.ts` (80 → 88), `runtimes/web/test/conformance.test.ts` (40 → 44), `fixtures/README.md` (table row `loading-success.vbie.json`, `loading-success.vbie` | `LoadingSuccess` | 200 × 200; image golden count 11 dirs × 4 = 44)

**Interfaces:**
- Consumes: every core command (T1–T5), `render_frame`.
- The script (Call 16) builds, in this order (ids are whatever `created` returns, hardcoded in the JSON):
  1. Artboard 1: `name` `LoadingSuccess`, `width` 200, `height` 200.
  2. Spinner:
     - `addShape ellipse [50, 50, 100, 100]`, then delete its Fill and set `name` `Spinner`;
     - `create Stroke {thickness 10, cap "round"}` with children SolidColor `#FF0D99FF` and `TrimPath {end 0.25}`.
  3. Check:
     - `addPath` with vertices (70, 102), (90, 122), (132, 80), open; `name` `Check`;
     - its Stroke gets `thickness 12, cap "round", join "round"`, and its SolidColor `#FF2FB344`;
     - `create TrimPath {end 0}` under that Stroke.
  4. `addAnimation name "LoadingSuccess" duration 1` (oneShot).
  5. Keys (`setKeyframe`) and the start key's interpolation (`setInterpolation`):

     | object.key | keys (time → value) | start interpolation |
     |---|---|---|
     | Spinner.rotation | 0 → 0, 0.35 → 4.1887903 | linear |
     | Spinner TrimPath.end | 0 → 0.05, 0.35 → 0.8 | cubic 0.42 0 0.58 1 |
     | Spinner TrimPath.offset | 0 → 0, 0.35 → 0.5 | linear |
     | Spinner.opacity | 0 → 1, 0.35 → 0 | hold |
     | Check.opacity | 0 → 0, 0.35 → 1 | hold |
     | Check TrimPath.end | 0.35 → 0, 0.65 → 1 | cubic 0 0 0.58 1 |
     | Check.scaleX, Check.scaleY | 0.35 → 0.6, 1 → 1 | spring stiffness 200 damping 12 |
- Fixture bytes: `write_json(editor.document())` (canonical; no editor block) and `editor.export_binary()`. `VBIE_UPDATE_GOLDEN=1` rewrites both, then the runtime and raster goldens are rewritten with their own commands (`fixtures/README.md`).
- Web or Flutter beyond the default tolerance only on anti-aliased edges (round caps, trims): add a `golden-img/overrides.json` entry and a README "Image tolerance overrides" line with the measured permille and the reason, as for `effects`. Any interior difference is a bug to fix, not an override.

- [ ] **Step 1: Write failing tests**
  - `loading_success.rs` `script_builds_the_loading_success_fixture`:
    - applying every batch to `Editor::new()` gives each batch's `created`;
    - the final `write_json` equals `fixtures/loading-success.vbie.json`, and `export_binary()` equals `fixtures/loading-success.vbie`;
    - `vbie_format::validate` accepts it;
    - undoing once per batch returns `Editor::new()`'s document.
  - `loading_success.rs` `frames_match_the_image_goldens`: for `t` in 0, 0.25, 0.5, 1, `render_frame(Some(<animation id>), t, 200, 200)` pixels equal `fixtures/golden-img/loading-success/t####.png`.
  - Golden suites: `fixtures_match_goldens`, `binary_draws_like_json`, `fixtures_are_canonical`, `images_match_goldens`, Web `decode`/`conformance`, and Flutter `draw_list_test`/`conformance_test` all include `loading-success`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core --test loading_success` → FAIL (no fixture).
- [ ] **Step 3: Implement** the script and test. Generate with `VBIE_UPDATE_GOLDEN=1` for `vbie-editor-core --test loading_success`, then `vbie-runtime --test golden`, then `vbie-raster --test golden_img`.
  - Inspect the four PNGs by eye: a blue arc at t0 and t0.25, a partly drawn green check at t0.5, the full check at t1.
  - Run `git diff --stat fixtures/golden fixtures/golden-img`: only `loading-success/` paths are added.
- [ ] **Step 4: Verify**
  - `cargo test --workspace`, clippy, fmt, both coverage commands → PASS.
  - `cargo run -p vbie-cli -- validate ../fixtures/loading-success.vbie` → `ok`.
  - `pnpm -r test` (web conformance) → PASS.
  - `cd runtimes/flutter && fvm flutter test` → PASS.
  - Existing golden files unchanged.
- [ ] **Step 5: Commit** `test: build the loading/success fixture with core commands and add its goldens` (+ Co-Authored-By line).

---

### Task 7: WASM and TS bridge for the pose, animation commands and AI foundations

**Files:**
- Modify: `core/crates/vbie-editor-wasm/src/lib.rs`, `editor/src/core/{types.ts, editor-core.ts}`, `editor/src/viewport/Viewport.tsx` (`core.drawList()`), `editor/test/editor-core.test.ts`, `AGENTS.md` (layer rule line for `vbie-editor-core`; status "P2c in progress"), `core/AGENTS.md` (layer 6 deps; an invariant: "a command that writes animatable values states how `keyed` routes it (Call 7)"; the contracts pointer adds this plan)

**Interfaces:**
- Consumes: T1–T5 Rust APIs.
- Produces: the WASM API and the TS API in Contracts. Private `*_json` helpers back the WASM methods, following the crate's pattern.
- `EditorCore`:
  - `#pose` is set by `setPose`, which compares by value and calls `bump()` on a change.
  - `apply` wraps per Call 7.
  - Queries spread `{ animation, time }` from the pose when it is set.
  - `drawList()` calls `wasm.draw(pose?.animation, pose?.time ?? 0)`.
  - `commandSchema()` parses `command_schema()`.

- [ ] **Step 1: Write failing tests**
  - `vbie-editor-wasm` native tests:
    - `draw_takes_a_pose`: bounce `draw_json(Some(6), 0.5)` → `Ok(n)` with n > 0; `Some(2)` → `Err` whose `error_json` code is `notAnimation`.
    - `render_frame_returns_png`: the first 4 bytes are the PNG signature.
    - `command_schema_is_json`: `serde_json::from_str::<Value>(&command_schema())` is Ok and contains `"keyed"`.
  - `editor-core.test.ts` (skipIf not built):
    - `pose_drives_draws_queries_and_keying`: open `bounce.vbie.json`.
      - `setPose({animation: 6, time: 0.5})` raises `revision` by 1 and notifies once; the same pose again does neither.
      - `bounds([2])!.aabb` ≈ `[75, 50, 50, 100]`, and `props([2]).y.value` ≈ 100.
      - `apply([{op: 'set', id: 2, key: 'x', value: 150}])` → `animations()[0].properties.find((p) => p.key === 'x')!.keyframes` equals `[{id: 15, time: 0.5, value: 150, interpolation: {type: 'linear'}}]`.
      - `setPose(null)`: `props([2]).x.value === 100`.
    - `ai_bridge`:
      - `renderFrame(200, 200, {animation: 6, time: 0.5})` starts with `[0x89, 0x50, 0x4e, 0x47]`;
      - `summary()` has `animations[0].name === 'Bounce'`;
      - `commandSchema()` is an object whose JSON text contains `"setKeyframe"`.
    - The existing first-draw golden assertion uses `drawList()`.
- [ ] **Step 2:** `cargo test -p vbie-editor-wasm` and `scripts/build-editor-wasm.sh && pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt; `scripts/build-editor-wasm.sh`; `pnpm --filter @vbie/editor test`, `exec tsc --noEmit`, `lint`, `build` → PASS.
- [ ] **Step 5: Commit** `feat(editor): bridge poses, animation commands, render_frame, summary and the command schema` (+ Co-Authored-By line).

---

### Task 8: Design/Animate modes, pose sync, playback and frame keys

**Files:**
- Create: `editor/src/app/{animate.ts, playback.ts}`, `editor/test/{animate.test.ts, playback.test.ts}`
- Modify: `editor/src/{store/ui.ts, app/shortcuts.ts, app/Toolbar.tsx, app/App.tsx, app/edit.ts, app/theme.css, viewport/Viewport.tsx}`, `editor/test/{shortcuts.test.ts, toolbar.test.tsx, edit.test.ts, app.test.tsx, viewport.test.tsx}`, `editor/AGENTS.md` (modes, pose, `keyed` wrapping, Call 9 keys)

**Interfaces:**
- Consumes: `EditorCore.{setPose, animations, apply}` (T7).
- Produces: `UiState` fields, `animate.ts`, `playback.ts`, and the `play`/`prevFrame`/`nextFrame` actions (TS UI contracts; Calls 8–9).
- `App`:
  - One `useEffect` subscribes to `ui` and calls `core.setPose(poseOf(ui.get()))` (also once at mount).
  - On every `revision` it calls `pruneAnimation(ui, core.animations())`.
  - `startPlayback(ui, () => current animation)` runs while `ui.playing`.
  - Actions:
    - `play` toggles `playing` only when `mode === 'animate'` and an animation is selected; at the end of a one-shot it restarts at 0;
    - `prevFrame`/`nextFrame` set `time: stepFrame(time, ∓1, duration)` and `playing: false`;
    - all three are no-ops in Design mode.
  - The canvas cell gets class `animate` in Animate mode (CSS `::after` frame, Call 8).
- `Toolbar`: a `role="group"` with `aria-label="Mode"` holding two buttons, `Design` and `Animate` (`aria-pressed`). Picking `Animate` on a document with no animation runs `edit(() => { const [id] = core.apply([{op: 'addAnimation', duration: 1}]); ui.set({animation: id}) })` before `mode: 'animate'`; the Toolbar receives an `onMode(mode)` prop from App.
- `makeEdit`: sets `playing: false` first when playing. `Viewport` pointer-down does the same.

- [ ] **Step 1: Write failing tests**
  - `animate.test.ts`:
    - `pose_of_follows_mode_and_animation`: design → `null`; animate + animation 6 + time 0.5 → `{animation: 6, time: 0.5}`; animate + `null` → `null`.
    - `prune_animation_after_undo` (Review Focus 1):
      - state `{animation 9, time 3, keys [5, 7], playing true}` + anims `[{id 6, duration 1, properties: [{keyframes: [{id 5}]}]}]` → `{animation 6, time 1, keys [5], playing true}`;
      - anims `[]` → `{animation null, time 0, keys [], playing false}`.
    - `step_frame_snaps_and_clamps`: `stepFrame(0.5, 1, 1)` ≈ 0.516667; `stepFrame(0.004, -1, 1) === 0`; `stepFrame(0.99, 1, 1) === 1`; `snap(0.0085)` ≈ 1/60.
  - `playback.test.ts` `advance` (duration 1):
    - loop `{time 0.9, dir 1}` dt 0.2 → time 0.1, done false;
    - pingPong → time 0.9, dir −1;
    - oneShot → time 1, done true;
    - oneShot speed 2 from 0 dt 0.25 → 0.5;
    - speed 0 → time unchanged, done true.
  - `shortcuts.test.ts`:
    - `Enter` → `play`, `k` → `play`;
    - code `Comma` → `prevFrame`, code `Period` → `nextFrame`;
    - `ArrowLeft` → `null` (the tool nudges);
    - `play_is_blocked_while_dragging`: `allowedWhileDragging('play') === false`.
  - `toolbar.test.tsx` `mode_buttons`: clicking `Animate` calls `onMode('animate')`; the pressed button follows `ui.mode`.
  - `edit.test.ts` `edit_pauses_playback` (Review Focus 4): `playing: true` → after `edit(run)`, `playing` is false and `run` ran.
  - `viewport.test.tsx` `pointer_down_pauses_playback`.
  - `app.test.tsx` (real core, skipIf not built):
    - `entering_animate_creates_the_first_animation`: new document, click `Animate` → `core.animations()` has one `Animation 1`, `ui.animation` is its id, the canvas cell has class `animate`, and `core.pose` is `{animation: id, time: 0}`.
    - `undo_of_the_first_animation_leaves_a_clean_pose` (Review Focus 1): ⌘Z → `ui.animation === null`, `core.pose === null`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser with `fixtures/bounce.vbie.json`:
  - Toggle the modes: the orange frame appears and goes.
  - Enter plays and pauses the bounce (ping-pong); `.` and `,` step frames.
  - ←/→ still nudge the selection, and a drag in Animate mode keys `x`/`y`.
- [ ] **Step 5: Commit** `feat(editor): add Design and Animate modes with playback and frame keys` (+ Co-Authored-By line).

---

### Task 9: Timeline I — animation tabs, settings, ruler and playhead

**Files:**
- Create: `editor/src/panels/{timeline.ts, Timeline.tsx}`, `editor/test/{timeline-model.test.ts, timeline.test.tsx}`
- Modify: `editor/src/{app/App.tsx, app/theme.css}` (grid row `timeline` at 240 px in Animate mode)

**Interfaces:**
- Consumes: `AnimationInfo`, `EditorCore.apply` (via `edit`), `LiveEdit`, `NumberField` (P2b T10), `snap`/`stepFrame` (T8).
- Produces: `PAD`, `xOf`, `timeOf`, `ticks` (TS UI contracts) and `Timeline({ core, ui, edit, anims }: { core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>; ui: Store<UiState>; edit: Edit; anims: AnimationInfo[] })`.
  - The track width comes from a `ResizeObserver`, falling back to 600 px when it reads 0 (jsdom).
  - The playhead is a 1 px `#ff8a00` line with a top handle on the ruler.
  - Fields edit the selected animation (Call 10).
  - The root element has `tabIndex={0}` and `aria-label="Timeline"`; its `keydown` (T10 adds ⌫) handles ←/→ = `stepFrame` and calls `stopPropagation()`.

- [ ] **Step 1: Write failing tests**
  - `timeline-model.test.ts`:
    - `ticks_follow_the_60fps_grid`: `ticks(1, 600)` has 61 entries (frames 0..60 step 1), majors exactly at frames 0 and 60. `ticks(2, 120)` has 25 entries (step 5), majors at 0, 60 and 120.
    - `time_x_round_trip`: `xOf(0.5, 600) === 308`; `timeOf(308, 600, 1) === 0.5`; `timeOf(310, 600, 1) === 0.5` (snapped); `timeOf(0, 600, 1) === 0`; `timeOf(10000, 600, 1) === 1`.
  - `timeline.test.tsx` (fake core recording `apply`; `anims` = bounce's; `ui.animation` 6):
    - `tabs_create_rename_delete`:
      - `+` → `apply([{op: 'addAnimation', duration: 1}])` and `ui.animation` = the returned id;
      - double-click the `Bounce` tab, type `Spin`, Enter → `apply([{op: 'set', id: 6, key: 'name', value: 'Spin'}])`;
      - Esc cancels with no apply;
      - `aria-label="Delete animation Bounce"` → `apply([{op: 'deleteAnimation', id: 6}])`.
    - `fields_edit_the_animation`:
      - Duration `2` + Enter → `set duration 2` on 6;
      - Loop `loop` → `set loop 'loop'`, and the select is blurred;
      - Speed `0.5` + Enter → `set speed 0.5`.
    - `ruler_drag_moves_the_playhead`: with `playing: true`, pointer-down on the ruler at clientX 310 (track left 0, width 616) → `ui.time === 0.5`, `playing === false`; a move to 10000 → `ui.time === 1`.
    - `play_button_toggles`: click → `playing` true; click → false.
    - `arrows_step_frames_when_focused`: focus the timeline, `ArrowRight` → `time` ≈ 1/60, and a window `keydown` spy is not called.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser:
  - Create, rename and delete animations (each is one ⌘Z).
  - Change duration, loop and speed.
  - Drag the playhead: the canvas scrubs smoothly, and the draw lists after the first carry no `DEFINE_PATH`. Check in DevTools by logging `decode(core.drawList()).filter(c => c.op === 'definePath').length` once.
- [ ] **Step 5: Commit** `feat(editor): add the timeline with animation tabs, settings, ruler and playhead` (+ Co-Authored-By line).

---

### Task 10: Timeline II — keyframe rows, selection, drag and delete

**Files:**
- Create: `editor/src/panels/TimelineRows.tsx`, `editor/test/timeline-rows.test.tsx`
- Modify: `editor/src/{panels/timeline.ts, panels/Timeline.tsx, app/App.tsx, app/theme.css}`, `editor/test/timeline-model.test.ts`

**Interfaces:**
- Consumes: `xOf`, `timeOf`, `PAD` (T9); `LiveEdit`; `ui.keys`, `ui.selection`.
- Produces: `rows`, `snapDelta`, `keysAt` (TS UI contracts) and `TimelineRows({ anim, scale, ui, live, edit })`, which renders each row as a label plus a track of ◆ (`role="button"`, `aria-label="Keyframe <label> <time>s"`, `aria-pressed` when selected) and segment lines (`aria-label="Segment <label> <time>s"`).
- The App passes `topmost(tree, selection)` plus descendants, as a node-id set, to `rows`.
- Key drag: pointer-down on a selected ◆ captures the pointer. Moves call `edit(() => live.change(() => [{op: 'moveKeyframe', ids: keys, delta}], 'preview'))`, and up commits. A pointer-down on an unselected ◆ first selects it (or ⇧ adds it). Esc (timeline keydown) or pointer-cancel calls `live.cancel()`.
- The timeline `keydown` adds ⌫/Delete → `edit(() => core.apply([{op: 'deleteKeyframe', ids: keys}]))`, then `keys: []`.

- [ ] **Step 1: Write failing tests**
  - `timeline-model.test.ts`:
    - `rows_for_the_selection`: bounce anim, nodes `{2}` → `[{id: 8, label: 'y', keys: [{id: 9, time: 0}, {id: 10, time: 1}]}, {id: 11, label: 'rotation', …}]`; `{}` → both rows; `{99}` → `[]`. A property with `objectType 'Rect'`, key `width` and nodeId 2 → label `Rect width`.
    - `snap_delta_lands_on_a_frame`: `snapDelta(0.5, 0.123)` ≈ 0.116667; `snapDelta(0, -0.001) === 0`.
    - `keys_at`: `keysAt(bounce, [2], 'y', 1.00005)` → `[10]`; `keysAt(bounce, [2], 'y', 0.5)` → `[]`.
  - `timeline-rows.test.tsx` (fake core; scale 600; `ui.selection [2]`):
    - `click_and_shift_click_select_keys`: click ◆ 9 → `keys [9]`; ⇧-click ◆ 12 → `[9, 12]`; ⇧-click ◆ 9 → `[12]`; the segment after 9 → `[9]`; a click on empty track → `[]`.
    - `drag_moves_selected_keys_in_one_step`: keys `[9, 12]`; pointer-down on ◆ 9, move +30 px, up → the core calls are `begin, apply([{op:'moveKeyframe', ids:[9,12], delta:0.05}]), rollback, begin, apply(same), commit`. A second drag cancelled with `pointerCancel` ends in `rollback` with no `commit`.
    - `delete_and_arrows_stay_in_the_timeline` (Review Focus 5): focus the timeline, keys `[9]`, `Backspace` → `apply([{op: 'deleteKeyframe', ids: [9]}])`, `keys []`, and the window `keydown` spy is not called. With focus on `document.body`, `Backspace` reaches the window and does not apply `deleteKeyframe`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser with `bounce.vbie.json` in Animate mode:
  - Select the Box: rows `y` and `rotation` show ◆.
  - Multi-select keys, drag them (one ⌘Z), drop one onto another (they merge), and ⌫ with the timeline focused.
  - Move the Box at a new playhead time: a ◆ appears in the `x` row.
- [ ] **Step 5: Commit** `feat(editor): show keyframe rows and select, drag and delete keyframes` (+ Co-Authored-By line).

---

### Task 11: Graph editor and segment interpolation

**Files:**
- Create: `editor/src/panels/{graph.ts, GraphEditor.tsx}`, `editor/test/{graph.test.ts, graph-editor.test.tsx}`
- Modify: `editor/src/{panels/Timeline.tsx, app/theme.css}`

**Interfaces:**
- Consumes: `setInterpolation` (T3), `LiveEdit`, `NumberField`, `Select` (P2b `PaintSection.tsx`), `ui.keys`.
- Produces: `PRESETS`, `segmentStarts`, `dragHandle`, `curvePath` (TS UI contracts) and `GraphEditor({ anim, keys, live, edit })`, which renders nothing when `segmentStarts` is empty (Call 11).
- SVG: 160 × 160 with an 8 px margin, y up. Handles are `<circle aria-label="Handle 1|2">`, dragged with pointer capture. Pointer to curve space: `x = (px − 8)/160`, `y = 1 − (py − 8)/160`, then `dragHandle`.

- [ ] **Step 1: Write failing tests**
  - `graph.test.ts`:
    - `presets`: `PRESETS.map((p) => p.label)` equals `['Linear', 'Ease', 'Ease in', 'Ease out', 'Ease in-out']`, with the Call 11 values.
    - `segment_starts`: bounce, keys `[9, 10, 12]` → the ids are `[9, 12]` (10 is last in its property).
    - `drag_handle_clamps`: `dragHandle({type:'cubic', x1:.42, y1:0, x2:.58, y2:1}, 1, [1.4, 3])` → `x1 1, y1 2` (others kept); handle 2 at `[-0.2, -1.5]` → `x2 0, y2 -1`.
    - `curve_path`: `curvePath({type:'cubic', x1:.25, y1:0, x2:.58, y2:1}, 160)` → `'M0 160 C40 160 92.8 0 160 0'`.
  - `graph-editor.test.tsx` (fake core; bounce anim):
    - `preset_applies_to_every_selected_segment`: keys `[9, 12]`, click `Ease out` → `apply([{op: 'setInterpolation', ids: [9, 12], interpolation: {type: 'cubic', x1: 0, y1: 0, x2: 0.58, y2: 1}}])`; `Linear` → `{type: 'linear'}`.
    - `handle_drag_is_one_live_edit`: keys `[9]`, drag `Handle 2` → `begin, apply, rollback, begin, apply, commit`. The last apply's interpolation is cubic with `x1 0.42, y1 0` unchanged.
    - `type_select_switches`: pick `Elastic` → `setInterpolation {type: 'elastic'}`, and the select is blurred. Rendered with an elastic interpolation `{amplitude 1, period 0.3, easing 'easeOut'}`, Amplitude `1.5` + Enter → `{type: 'elastic', amplitude: 1.5, period: 0.3, easing: 'easeOut'}`. A spring's Stiffness `200` + Enter → `{type: 'spring', mass: 1, stiffness: 200, damping: 10}`.
    - `hidden_without_a_segment`: keys `[10]` → renders nothing.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser:
  - Select a key with a successor: the graph shows its curve.
  - Drag the handles while playing back (the motion follows), and apply each preset, hold, elastic and spring.
  - Each change is one ⌘Z.
- [ ] **Step 5: Commit** `feat(editor): add the graph editor with cubic handles, presets and elastic/spring fields` (+ Co-Authored-By line).

---

### Task 12: ◆ keyframe toggles in the design panel, ADR 0006, docs and the P2 walkthrough

**Files:**
- Create: `editor/src/panels/{keys.ts, KeyToggle.tsx}`, `editor/test/keys.test.ts`, `docs/adr/0006-editor.md`
- Modify: `editor/src/{panels/DesignPanel.tsx, panels/PaintSection.tsx, panels/EffectsSection.tsx, app/App.tsx, app/theme.css}`, `editor/test/design-panel.test.tsx`, `editor/AGENTS.md` (folder map: timeline, graph, keys), `AGENTS.md` (status: P2 done)

**Interfaces:**
- Consumes: `AnimationInfo`, `keysAt` (T10), `EditorCore.props` at the pose.
- Produces: `KeyState`, `KeyContext`, `keyState`, `toggleKey` (TS UI contracts).
  - `KeyToggle({ state, label, onToggle })` is a `<button aria-label="Keyframe <label>" aria-pressed={state === 'key'}>◆</button>` with class `key-<state>` (Call 12).
  - `DesignPanel`, `PaintSection` and `EffectsSection` take `keys: KeyContext | null`. The App passes `{ animation, time }` in Animate mode, else `null`. Each toggle runs `edit(() => core.apply(toggleKey(...)))`; `value` reads `core.props([id])[key].value`.
- ADR `docs/adr/0006-editor.md` (Status Accepted, Context, Decision, Consequences) records:
  - the document in Rust behind JSON commands (P2 spec Approaches), transactions, the 200-step history, full preview rebuild per change (ponytail) and delta draw lists (Call 2), poses (Calls 1, 4);
  - the `keyed` routing (Call 7) and why it is a command rather than editor state;
  - the UI rulings from the ledgers (the Global Constraints list);
  - the M6/M7 rulings (Calls 4, 9);
  - the AI foundations (Calls 13–15) incl. the `png` and `schemars` dependency calls;
  - SVG import scope (P2b Call 13), one artboard;
  - masks moved to P3 (spec Non-goals: a new opcode on every runtime, not needed for loading/success).

- [ ] **Step 1: Write failing tests**
  - `keys.test.ts` (bounce anim):
    - `key_state`: `keyState({animation, time: 0}, [2], 'y') === 'key'`; at time 0.5 → `'animated'`; key `'x'` → `'none'`. With ids `[2, 3]` and key `'y'` at time 0 → `'animated'` (3 has no key).
    - `toggle_key`: at time 0, `'y'` → `[{op: 'deleteKeyframe', ids: [9]}]`. At time 0.5, `'x'` with `value: () => 100` → `[{op: 'setKeyframe', animationId: 6, id: 2, key: 'x', time: 0.5, value: 100}]`. Ids `[2, 4]` → one `setKeyframe` per id.
  - `design-panel.test.tsx`:
    - `key_toggles_in_animate_mode`: with `keys` set, buttons `Keyframe x`, `Keyframe y`, `Keyframe rotation` and `Keyframe opacity` exist, and none for W/H. Clicking `Keyframe x` applies the `toggleKey` commands.
    - `no_toggles_in_design_mode`: `keys null` → no `Keyframe` buttons.
    - `paint_color_has_a_toggle`: a solid fill shows `Keyframe color`, targeting the SolidColor id.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above and write the ADR and AGENTS updates.
- [ ] **Step 4: Verify** — full P2 gate:
  - `cargo test --workspace`, clippy, fmt, both coverage commands;
  - `scripts/build-editor-wasm.sh`; `pnpm -r test`; `pnpm --filter @vbie/editor exec tsc --noEmit`, `lint`, `build`;
  - `cd runtimes/flutter && fvm flutter test` → PASS;
  - P1 goldens unchanged, and `cargo tree -i vbie-editor-core --workspace -e normal` per Global Constraints.
  - In-app walkthrough from an empty document, with screenshots into `docs/progress/img/p2c-<step>.png` for the controller's results page:
    1. Draw the spinner (ellipse, stroke, trim) and the check (pen, stroke, trim).
    2. Enter Animate mode and key the spinner's rotation and trim end with the ◆ toggles and canvas edits.
    3. Key the check's trim end and scale pop, then shape the segments in the graph editor (ease, spring).
    4. Play it with Enter, then save, export `.vbie`, and play it in `pnpm --filter web-gallery dev`. Drop the file into `fixtures/` only for the check, then delete it.
  - Also check the P2a/P2b manual carries here: the real File System Access pickers, the system clipboard via real keys, and a macOS native color panel drag stays one undo step.
- [ ] **Step 5: Commit** `feat(editor): add keyframe toggles to the design panel and record the editor ADR` (+ Co-Authored-By line).
