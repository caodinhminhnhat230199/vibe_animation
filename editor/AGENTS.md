# editor

Figma-like web editor for `.vbie` files. A thin shell: the document, commands, undo and geometry queries live in Rust (`vbie-editor-core`, exposed by `vbie-editor-wasm`); this app holds UI state and read-only snapshots only.

## Folder map

```
src/
  core/      bridge to vbie-editor-wasm (EditorCore: commands, begin/commit, queries, draw, play_*) and LiveEdit (live.ts)
  store/     UI store (useSyncExternalStore: tool, selection, camera, machine/layer/graphSel, preview, log) - no document data
  viewport/  camera math, Canvas2D replay of the core draw list (@vbie/web Replayer), overlay drawing, Preview pointer forwarding
  tools/     one pointer state machine per tool (Select, Hand, Shape with Line and Arrow, Pen, Vertex, Text, Bone, Eyedropper, Brush, Weights)
  panels/    layers tree (top first, click/shift/mod select, Shape right-click mask toggle + M/L badge) and design fields (X, Y, W, H, rotation, opacity, blend, mask + invert, corner radius, fills, strokes, gradients, trim, dash, TextSection for Text layout/runs/font import; type or scrub, one LiveEdit undo step)
             bottom panel (BottomPanel.tsx): Timeline | State Machine tabs in Animate mode (or Preview)
             timeline (Animate mode: animation tabs, play, Duration/Loop/Speed, ruler, playhead, Events row and keyframe rows in TimelineRows.tsx; model in timeline-model.ts)
             graph editor (GraphEditor.tsx, model in graph.ts): interpolation of selected timeline segments (reused for StateTransition mix curves)
             keys (KeyToggle.tsx, model in keys.ts): the design panel's ◆ keyframe toggles in Animate mode
             state machine (StateMachinePanel.tsx, StateGraph.tsx, sm-graph.ts): machine/layer tabs, inputs (InputsPanel.tsx), events (EventsPanel.tsx), listeners (ListenersPanel.tsx), inspector + conditions (SmInspector.tsx, Conditions.tsx)
  io/        file open/save/export (File System Access pickers, else input/download), editor-block view restore, clipboard (node clips, SVG text), pictures scaled down for the core (image.ts) and import messages
  app/       layout, theme.css, shortcuts, modes and playback (animate.ts, playback.ts), machine pruning (machine.ts), Preview controller (preview.ts)
             App.tsx wires these together: files and saved state (use-files.ts), clipboard (use-clipboard.ts), pose sync (use-pose-sync.ts), layer commands (layer-actions.ts), select all, order and flip (arrange.ts), copy and paste style (copy-style.ts), palette (use-palette.ts), AI settings (use-agent-settings.ts), left column (LeftSidebar.tsx)
  export/    sharing without a server: MP4 (WebCodecs), GIF, link; ClipPlayer plays exported bytes in a second EditorCore; StateTour leads a state machine through every state
  viewer/    the page a shared link opens (view.html), bundled into the editor by vite.config.ts
  templates/ generated documents to start from; edit scripts/templates/*.mjs, then node scripts/build-templates.mjs
../e2e/      the production build driven in Chrome
```

## Rules

- React holds only UI state and read-only snapshots. Tools and panels change the document only through `src/core/`.
- TS geometry works on boxes and paths the core returns: camera/screen transforms, handle and vertex math, snapping (`tools/snap.ts`) and paint defaults. Bounds, hit testing and world transforms come from core queries.
- No state library, router or UI kit. Plain CSS with variables from `src/app/theme.css`.
- The viewport only marks itself dirty in `subscribe` and redraws on `requestAnimationFrame`: a drag move fires two notifications (rollback, then apply), so never redraw synchronously inside a listener.
- Pure modules are tested with Vitest; React Testing Library (jsdom) only where a component holds logic.

## Performance rules

- A panel must not query once per layer in a render. Add one core query that answers for the whole document (as `geometryShapes` does).
- `EditorCore` caches the structural queries (`tree`, `geometryShapes`, `animations`, `stateMachines`, `events`, `artboards`) until the core reports `DIRTY_TREE` or the document is replaced. Treat their results as read-only. A query whose answer changes with a transform or paint edit must not join that cache.
- Key memos on `docRevision` for document data. `revision` also changes on every playhead tick.
- `LayerRow` is memoized: give it plain values and the panel's one stable handler object.
- Hiding a layer sets its opacity to 0. The old value is in `ui.hiddenOpacity` and the saved editor block.

## Interaction rules

- Every document change from the UI outside the canvas tools (panels, layers, toolbar, shortcuts, clipboard, import) goes through `edit(run, own?)` (`app/edit.ts`). It finishes the active tool and commits every open LiveEdit but `own` before it mutates.
- A live gesture (field scrub, color drag, tool drag) is one `LiveEdit` (`core/live.ts`): one undo step; Esc or a cancel rolls it back; every exit path (pointer-up, blur, unmount, the next press or key) commits or cancels it. Builders run after the rollback, so they read the start state. Panels share the DesignPanel's one LiveEdit through `liveChange`.
- Scrubbing a Mixed (`null`) field sends `{ delta }`: each object moves from its own start value. Typing into it sets every object to that value.
- `Tool.finish()` runs before non-camera shortcuts, on a tool switch or unmount, and inside `edit()`.
- While a canvas drag is active, the Viewport runs camera shortcuts only and stops clipboard events in the capture phase; a lost pointer-up or a window blur cancels the drag.
- `ui.editing` (path edit mode) is kept valid in one place: `watchEditing` and `pruneSelection` (`app/selection.ts`). Similarly `pruneMachine` (`app/machine.ts`) keeps `ui.machine`, `ui.layer` and `ui.graphSel` valid on every core notification.
- Graph drags (`panels/StateGraph.tsx`, Review Focus 1–2):
  - Node drags run through one `LiveEdit` (`edit(…, live)`), snapshot start coords `(x0, y0)`, cancel zero-delta moves with no undo step, and commit on pointer-up. Esc, pointer-cancel, lost capture, window blur, a second pointer, or unmount roll back; while any graph drag runs, `window` capture listeners swallow clipboard events and block all keys except Esc. Click suppression after a drag is scoped to `<svg>` (not `.sm-graph`) with a `setTimeout(..., 0)` fallback clear so `.sm-bar` clicks are never eaten.
  - Transition connect drags (from `.sm-port`) and empty-background pans are UI-only gestures (no `LiveEdit`) under the same capture-phase drag gate; connect drops apply one `addTransition` only on valid targets (never Entry, Any, or empty space).
  - `⌫`/`Delete` in `.sm-graph` deletes only the selected non-fixed state (`animation` / `blend1D`) or transition, protects Entry/Any/Exit, and stops propagation so canvas layers are never deleted.
- Selects and the color swatch blur after a change, so the next letter key reaches the shortcuts. Typed drafts (NumberField, hex) latch their target on focus: a blur commit goes to what the field showed.
- A tool's `key()` runs before the shortcuts. Shortcuts, Space panning and the clipboard handlers ignore editable targets (`editable`, `app/dom.ts`), while allowing Esc and `⇧Space` from Preview's live checkboxes/sliders.
- Preview mode (`app/preview.ts`, Call 12): `⇧Space` (handled before plain `Space` panning) or Toolbar `Preview` enters/leaves Preview (`Esc` exits). Entering finishes active tools/LiveEdits via `edit(() => {})`, snapshots `{ tool, selection, editing, mode, tab }`, clears `editing`, and starts `core.playStart`. While `ui.preview` is true: `makeEdit` rejects all document changes (`Leave Preview to edit`), `App` ignores undo/redo/copy/paste and applies native `inert` to layers/design/graph/listeners/events/tabs, `Viewport` hides tool/selection overlays and forwards canvas pointer events (`pointerKinds`) in artboard coordinates while allowing only `allowedInPreview` shortcuts (camera + `preview`) and Space panning, and leaving stops the session, calls `core.invalidateDraw()`, and restores the snapshot + prunes selection/machines.
- Masks (`LayersPanel` + `DesignPanel`, P3c): right-clicking a `Shape` row (`depth > 0`) opens `"Use as mask"` / `"Stop using as mask"` (dismissed by capture `Escape`, capture outside `pointerdown`, window `blur`, capture `scroll`, or unmount; `Artboard`/`Group`/`Image` dismiss without opening), and masked shapes show an `M` (`Alpha mask`) or `L` (`Luminance mask`) badge from `TreeNode.mask`. `DesignPanel` exposes `Mask` (`None` / `Alpha` / `Luminance` / `Mixed`) and conditional `Invert` (when `maskMode` is mixed or non-`none`, with `indeterminate` for mixed), with no `Keyed` diamond toggle. Unsetting a mask or clearing `Invert` uses `{ op: 'unset', id, key }` (`Command::Unset`, since `Command::Set` rejects `null`), returning `minRuntime` to `1.0`.
- Text (`tools/text.ts` + `panels/TextSection.tsx`, P4a): `Text (T)` creates an auto-sized Text node on click or fixed box on drag, embedding `editor/src/assets/Roboto-Regular.ttf` once per document via `DefaultFontLoader` (`default-font.ts`) and reusing `core.fonts()[0]` afterwards. `DesignPanel` guards `core.shape(ids[0])` with `!isText` (`'align' in props`) because `Text` shares `blendMode`. `TextSection` edits layout (`align`/`wrap`/`overflow`/`lineHeight`/`letterSpacing`), per-run `name`/`text`/`font`/`fontSize`/`color`, adds/removes runs (`>= 1` kept), imports `.ttf`/`.otf` (`<= 16 MB`, atomic transaction), and exposes Animate ◆ key toggles.
- Rig (`tools/bone.ts` + `panels/RigSection.tsx`, P4b): `Bone (B)` click-drops a 50-unit Bone or drags its length/angle; a selected Bone becomes the parent of the next Bone, with the posed full world matrix inverted for correct local coordinates under unequal/mirrored scale. The canvas overlay shows bones outside Preview. `RigSection` edits Bone length with an Animate ◆ toggle and binds/unbinds individual `PointsPath`s, with numeric vertex weights (up to four positive influences) and a 64-bone picker cap. Unbind deletes `Skin` in one core `delete` command, which cascades its path's `VertexWeight`s and their keyframes cleanly. Document changes go through `edit()`/`LiveEdit`; the current path choice is UI state only.
- Canvas handles for a constraint's numbers live in `tools/constraint-handles.ts` (ADR-0022). `SelectTool` caches them by core revision, because the overlay draws them on every frame.
- Motion panel (`panels/MotionPanel.tsx` + `motion-presets.ts`, ADR-0022): add a motion by adding a line to `MOTIONS`; the core tool does the keys. Do not query each layer in `misfit`: it runs on every move of a drag.
- Drawing tools without AI (ADR-0006, last section): `BrushTool`, `WeightTool`, `RepeatPanel`, and the dialogs in `panels/InsertDialogs.tsx` (icons, pixel art, rig a picture) call shared core tools through `core.callTool` / `core.referenceTool`. Do not rebuild their geometry in TS.
- Motion path handles (`tools/motion-path.ts`) belong to `SelectTool` and write through `core.applyAt`, at the key's own time. My motions (`core/my-motions.ts`) is browser storage, never document data.
- A new dialog uses `useDialog` and `aria-modal="true"`; that attribute also keeps copy and paste away from the document behind it.
- My style (`core/my-style.ts`, ADR-0022) is browser storage, never document data.
- Constraints & IK (`panels/ConstraintsSection.tsx` + `panels/constraints.ts`, P4c): rendered in `DesignPanel` for any single selected node (`Group`/`Bone`/`Shape`/`Image`/`Text`), exposing `+ Constraint` (`IK` gated to `Bone`, excluding IK-chain bones; `FollowPath` gated to geometry-bearing `Shape`s; `Transform`/`Rotation`/`Scale`/`Distance`), degrees↔radians conversion on `offsetAngle`, and Animate ◆ toggles (`strength`, `offsetAngle`, `distance`, `pathOffset`). `Viewport` refreshes `bones` and `constraints` on `docDirty` and `rigDirty` (covering Preview exit without a revision bump), and `drawConstraints` draws a `[4, 4]` dashed link + target marker when a constraint's `parentId` or `targetId` is selected outside Preview.

## Modes, pose and playback

- `ui.mode` is `design` or `animate` (toolbar Design | Animate, no key). App keeps `core.setPose(poseOf(ui))` in sync: Design or no animation → pose `null` (base values); Animate → `{ animation: ui.animation, time: ui.time }`. The canvas cell gets class `animate` (orange frame).
- With a pose, `EditorCore.apply` wraps every non-empty batch in one `keyed` command, so tools, LiveEdit and panels key at the playhead unchanged. Never send `keyed` yourself while a pose is set (keyed cannot nest).
- The pose may become `null` at any revision: `EditorCore` drops it when its animation leaves the document (undo, delete, rollback, open). On every core notification App runs `pruneAnimation` first, in the same call stack (missing animation → first one or `null`, time clamped to the duration, `ui.keys` kept to existing keyframes), so no UI change sets a stale pose back. Read `ui.animation` as possibly null in Animate mode.
- Entering Animate on a document without animations creates "Animation 1" (1 s) through `edit()`: one undo step.
- Keys: Enter or K plays/pauses (Animate mode with an animation; a pen or vertex session sees Enter first; Enter on a focused button clicks the button instead; blocked mid-drag); `,`/`.` (by `code`, after letters: Dvorak V stays Move) step one frame and pause; ←/→ nudge on the canvas and step frames only while the timeline has focus (its `keydown` stops propagation). A one-shot at its end restarts from 0. The mode buttons blur after a click.
- Playback (`startPlayback`, requestAnimationFrame) runs while `ui.playing`. It stops on a one-shot's end, when the animation or Animate mode goes away, on window blur and unmount. Ping-pong restarts forward on every resume.
- Every stop goes through `pause(ui, anims)` (`app/animate.ts`): the playhead lands on the 60 fps grid, within the duration, so later keys sit on frames. Pause sites: K/Enter, the mode switch, `edit()`, window blur, a capture-phase `pointerdown` on window (App: any press anywhere, before a field latches its start value), and in the Viewport a canvas press and any key that may edit (not a playback key, camera action or bare modifier). No edit keys a moving playhead.
- The capture-phase pause skips presses on `[data-play]` (the timeline's play button), so the button toggles from the state before the press (`togglePlay`).
- Timeline (`panels/Timeline.tsx`, Call 10): tabs (click selects, double-click renames, × deletes, + adds), settings through one LiveEdit, and the ruler: a press or drag sets `ui.time` (snapped, pointer capture, pauses). Moving the playhead is UI state only: no document edit, no undo step; a lost button (move with `buttons` 0) or window blur ends the drag. The track width comes from a ResizeObserver (600 px while it reads 0). Duration commits on the frame grid (min 1/60 s).
- Timeline keys: tabs use a roving tabIndex for keyboard users (the selected tab is in the tab order). With focus on a tab, ←/→ move to the previous/next tab and select it; anywhere else in the timeline (outside editable fields) ←/→ step frames. A mouse click on a tab (`detail > 0`) moves focus to the timeline root, so ←/→ then step frames. Both stop propagation, also with no animation selected, so the canvas never nudges from the timeline.
- Keyframe rows (`panels/TimelineRows.tsx`, Call 10): one row per KeyedProperty on the selected nodes and their descendants (App passes the node set; all rows when nothing is selected), a 96 px label column (`LABEL_W`) and 24 px rows (`ROW_H`). The ruler cell sits after the same column, and its width sets the scale.
- Key selection (`ui.keys`): click selects, ⇧-click toggles, a segment selects its start key, a click on empty track clears, a drag on empty track marquee-selects (⇧ adds). A press on an unselected ◆ selects it first (so its click does nothing more); the click after a drag or a marquee keeps the selection.
- Key drag: a press on a ◆ captures the pointer; moves preview `moveKeyframe { ids: keys, delta }` (delta snapped so the grabbed key lands on a frame) through `edit(…, live)` on the timeline's one LiveEdit, and pointer-up commits it: one undo step. The delta is clamped so every dragged key stays within [0, duration] (from the keys' own times): a group stops at an edge instead of collapsing there, where the core would delete colliding keys. The drag listens on window, so it survives the grabbed ◆ unmounting (a selection change mid-drag). Esc (window capture, also before the first move), pointer-cancel, lost capture, a lost pointer-up, window blur, a second pointer and unmount roll it back; a drag whose LiveEdit was closed elsewhere stops previewing. A drag back to zero delta rolls back, so no empty undo step.
- Selected keys hidden by a narrower node set leave `ui.keys` (one effect in TimelineRows), so ⌫ deletes only shown keys. `TimelineRows` is memoized and App keeps the node Set's identity per id list, so playback frames do not rebuild the rows.
- Opening a file clears `ui.keys` and re-picks the animation (`animation: null`, then `pruneAnimation`): ids restart per document. Undo/redo commit every open LiveEdit first (a key drag, a field scrub), and their errors go to the status line.
- With the timeline focused (outside editable fields), ⌫/Delete deletes the selected keys through `edit()` and clears `ui.keys`; the event never reaches the canvas, so nodes are deleted only with focus elsewhere.
- Keys past a shrunk duration are drawn at the track end, marked `past` (hollow, dashed), and stay selectable, draggable (from where they are drawn) and deletable.
- Deleting (or undoing) the last animation returns to Design mode: `pruneAnimation` sets `mode: 'design'` in the same `ui.set` that clears the animation.
- Graph editor (`panels/GraphEditor.tsx`, Call 11): 200 px at the timeline's right end, shown while a selected key starts a segment (`segmentStarts`: a later key in its property). Edits go to all selected segment starts through `edit()` and the timeline's one LiveEdit; their builders read the segments latched while no LiveEdit was open (the gesture's start), as previews re-render the panel with previewed values. The type select (blurs after a change; `Mixed` when the types differ) and the presets (above the curve, so they stay visible in a short timeline) set one interpolation on all. A handle or parameter edit changes only that handle or parameter in each segment's own interpolation: one `setInterpolation` per distinct result, in one apply (one undo step). The curve shows only when every segment is cubic, the elastic/spring `NumberField`s only when every segment has that type; differing values show Mixed, and a Mixed scrub sends `{ delta }` per segment. A handle drag (`Handle 1|2`, SVG 160 × 160 with an 8 px margin, y up) keeps the press offset from the handle centre, previews and commits on pointer-up. Handle x is clamped to [0, 1], y is free. The drag listens on window; Esc, a lost pointer-up, pointer-cancel, lost capture, window blur, a second pointer and unmount roll it back, and a drag back to the start leaves no undo step.
- ◆ toggles (`panels/KeyToggle.tsx`, model `panels/keys.ts`, Call 12): App passes `keys = { animation, time }` to the DesignPanel in Animate mode with an animation, else `null` (no ◆, Design layout unchanged). X, Y, ⟳, opacity, corner radius, solid and stop colors, stop position, thickness, trim and dash fields get one; W/H never (they map to size or scale). State: `key` (filled, `aria-pressed`) when every target has a key within 1e-4 s of the playhead, `animated` when some target is keyed in the animation, else `none`. A click runs `edit(() => core.apply(toggleKey(…)))`: `key` deletes those keys, otherwise each target gets a `setKeyframe` with its posed `props` value (one undo step; `apply` wraps it in `keyed`, which passes animation commands through). So a click on a ◆ where only some targets have a key at the playhead re-keys every target. The DesignPanel builds one `Keying` (`keys`, `core`, `edit`; null in Design mode) and passes it to `PaintSection` and `EffectsSection` as `keying`.
- ⟳ on one node sends `set rotation` (its posed rotation plus the turn the field shows), not a matrix: in Animate mode it keys `rotation`, so 180° and 360° key a turn. Several nodes still get one `transform` about the box centre.

## WASM

`src/wasm/` is generated by `scripts/build-editor-wasm.sh` and git-ignored. Build it before `tsc`, the tests or `dev`.

P6 agent tools are defined and executed in `vbie-editor-core::tools`; `EditorCore.callTool` uses the WASM bridge for both JSON and PNG results. The bridge caps raw argument JSON before parsing, and edit tools use the same validated command bus and draft transactions as the rest of the editor.

The AI Agent tab uses the local gateway's `mock` provider. The App starts one draft through `edit()`, then the agent runs tools inside that transaction. Accept commits one undo step. Reject, Escape, file replacement, Undo/Redo and App unmount cancel it. Switching between Design, Animate and Preview or between the inspector tabs does not, also while the agent is still working: Preview restarts on each of its edits, and a run that finishes there is applied or left for review as usual. Canvas tools, layers and timeline edits are locked during the draft, while the canvas and timeline can still show its changes. The agent may pause a run with `ask_user`; the chat shows the question and `AgentDraft.answer()` resumes it (ADR-0019). See ADR-0009 and the [browser walkthrough](../docs/progress/2026-12-15-p6-results.html).

`EditorCore.drawList()` returns a zero-copy view (at the pose) into WASM memory (ADR-0005): valid only until the next WASM call. Decode it at once; never store it. The view is built from the module's `memory.buffer` after `draw`, because memory growth detaches old buffers.

## Commands

```bash
scripts/build-editor-wasm.sh
pnpm --filter @vbie/editor dev|test|build
pnpm --filter @vbie/editor exec tsc --noEmit
pnpm --filter @vbie/editor lint
pnpm --filter @vbie/editor test:e2e
```
