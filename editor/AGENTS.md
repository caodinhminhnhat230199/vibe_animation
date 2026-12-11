# editor

Figma-like web editor for `.vbie` files. A thin shell: the document, commands, undo and geometry queries live in Rust (`vbie-editor-core`, exposed by `vbie-editor-wasm`); this app holds UI state and read-only snapshots only.

## Folder map

```
src/
  core/      bridge to vbie-editor-wasm (EditorCore: commands, begin/commit, queries, draw) and LiveEdit (live.ts)
  store/     UI store (useSyncExternalStore: tool, selection, camera, ...) - no document data
  viewport/  camera math, Canvas2D replay of the core draw list (@vbie/web Replayer), overlay drawing
  tools/     one pointer state machine per tool
  panels/    layers tree (top first, click/shift/mod select) and design fields (X, Y, W, H, rotation, opacity, blend, corner radius, fills, strokes, gradients, trim, dash; type or scrub, one LiveEdit undo step)
             timeline (Animate mode: animation tabs, play, Duration/Loop/Speed, ruler and playhead; model in timeline-model.ts)
  io/        file open/save/export (File System Access pickers, else input/download), editor-block view restore, clipboard (node clips, SVG text) and import messages
  app/       layout, theme.css, shortcuts, App.tsx, modes and playback (animate.ts, playback.ts)
```

## Rules

- React holds only UI state and read-only snapshots. Tools and panels change the document only through `src/core/`.
- TS geometry works on boxes and paths the core returns: camera/screen transforms, handle and vertex math, snapping (`tools/snap.ts`) and paint defaults. Bounds, hit testing and world transforms come from core queries.
- No state library, router or UI kit. Plain CSS with variables from `src/app/theme.css`.
- The viewport only marks itself dirty in `subscribe` and redraws on `requestAnimationFrame`: a drag move fires two notifications (rollback, then apply), so never redraw synchronously inside a listener.
- Pure modules are tested with Vitest; React Testing Library (jsdom) only where a component holds logic.

## Interaction rules

- Every document change from the UI outside the canvas tools (panels, layers, toolbar, shortcuts, clipboard, import) goes through `edit(run, own?)` (`app/edit.ts`). It finishes the active tool and commits every open LiveEdit but `own` before it mutates.
- A live gesture (field scrub, color drag, tool drag) is one `LiveEdit` (`core/live.ts`): one undo step; Esc or a cancel rolls it back; every exit path (pointer-up, blur, unmount, the next press or key) commits or cancels it. Builders run after the rollback, so they read the start state. Panels share the DesignPanel's one LiveEdit through `liveChange`.
- Scrubbing a Mixed (`null`) field sends `{ delta }`: each object moves from its own start value. Typing into it sets every object to that value.
- `Tool.finish()` runs before non-camera shortcuts, on a tool switch or unmount, and inside `edit()`.
- While a canvas drag is active, the Viewport runs camera shortcuts only and stops clipboard events in the capture phase; a lost pointer-up or a window blur cancels the drag.
- `ui.editing` (path edit mode) is kept valid in one place: `watchEditing` and `pruneSelection` (`app/selection.ts`).
- Selects and the color swatch blur after a change, so the next letter key reaches the shortcuts. Typed drafts (NumberField, hex) latch their target on focus: a blur commit goes to what the field showed.
- A tool's `key()` runs before the shortcuts. Shortcuts, Space panning and the clipboard handlers ignore editable targets (`editable`, `app/dom.ts`).

## Modes, pose and playback

- `ui.mode` is `design` or `animate` (toolbar Design | Animate, no key). App keeps `core.setPose(poseOf(ui))` in sync: Design or no animation → pose `null` (base values); Animate → `{ animation: ui.animation, time: ui.time }`. The canvas cell gets class `animate` (orange frame).
- With a pose, `EditorCore.apply` wraps every non-empty batch in one `keyed` command, so tools, LiveEdit and panels key at the playhead unchanged. Never send `keyed` yourself while a pose is set (keyed cannot nest).
- The pose may become `null` at any revision: the core drops it when its animation leaves the document (undo, delete, rollback, open). On every core notification App runs `pruneAnimation` first, in the same call stack (missing animation → first one or `null`, time clamped to the duration, `ui.keys` kept to existing keyframes), so no UI change sets a stale pose back. Read `ui.animation` as possibly null in Animate mode.
- Entering Animate on a document without animations creates "Animation 1" (1 s) through `edit()`: one undo step.
- Keys: Enter or K plays/pauses (Animate mode with an animation; a pen or vertex session sees Enter first; Enter on a focused button clicks the button instead; blocked mid-drag); `,`/`.` (by `code`, after letters: Dvorak V stays Move) step one frame and pause; ←/→ nudge on the canvas and step frames only while the timeline has focus (its `keydown` stops propagation). A one-shot at its end restarts from 0. The mode buttons blur after a click.
- Playback (`startPlayback`, requestAnimationFrame) runs while `ui.playing`. It stops on a one-shot's end, when the animation or Animate mode goes away, on window blur and unmount. Ping-pong restarts forward on every resume.
- Every stop goes through `pause(ui, anims)` (`app/animate.ts`): the playhead lands on the 60 fps grid, within the duration, so later keys sit on frames. Pause sites: K/Enter, the mode switch, `edit()`, window blur, a capture-phase `pointerdown` on window (App: any press anywhere, before a field latches its start value), and in the Viewport a canvas press and any key that may edit (not a playback key, camera action or bare modifier). No edit keys a moving playhead.
- The capture-phase pause skips presses on `[data-play]` (the timeline's play button), so the button toggles from the state before the press (`togglePlay`).
- Timeline (`panels/Timeline.tsx`, Call 10): tabs (click selects, double-click renames, × deletes, + adds), settings through one LiveEdit, and the ruler: a press or drag sets `ui.time` (snapped, pointer capture, pauses). Moving the playhead is UI state only: no document edit, no undo step; a lost button (move with `buttons` 0) or window blur ends the drag. The track width comes from a ResizeObserver (600 px while it reads 0). Duration commits on the frame grid (min 1/60 s).
- Timeline keys: tabs use a roving tabIndex (the selected tab is in the tab order). With focus on a tab, ←/→ move to the previous/next tab and select it; anywhere else in the timeline (outside editable fields) ←/→ step frames. Both stop propagation, also with no animation selected, so the canvas never nudges from the timeline.
- Deleting (or undoing) the last animation returns to Design mode: `pruneAnimation` sets `mode: 'design'` in the same `ui.set` that clears the animation.
## WASM

`src/wasm/` is generated by `scripts/build-editor-wasm.sh` and git-ignored. Build it before `tsc`, the tests or `dev`.

`EditorCore.drawList()` returns a zero-copy view (at the pose) into WASM memory (ADR-0005): valid only until the next WASM call. Decode it at once; never store it. The view is built from the module's `memory.buffer` after `draw`, because memory growth detaches old buffers.

## Commands

```bash
scripts/build-editor-wasm.sh
pnpm --filter @vbie/editor dev|test|build
pnpm --filter @vbie/editor exec tsc --noEmit
pnpm --filter @vbie/editor lint
```
