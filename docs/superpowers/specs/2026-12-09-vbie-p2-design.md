# vbie P2 — Editor core: design

Status: approved for execution. The user asked to proceed without further questions ("bắt tay vào làm luôn"). Every "Call:" below is the author's decision and can be changed.
Parent spec: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html`. See §7 Editor, §8 AI agent and §19 roadmap P2.
Base: branch `feat/p2-editor`, forked from `feat/p1-format-v1` (80a137f). Commits stay local: no remote, no push.

## Intent

P2 delivers the first editor, so a designer can build an animation without a developer. P2 is done when a designer, starting from an empty file, can make a loading/success animation in the editor and export a `.vbie` that plays the same on Web, React and Flutter.

The designers use **Figma** every day. The editor should therefore feel like Figma wherever Figma has an equivalent: layout, tools, shortcuts, canvas navigation and the design panel. It borrows from Rive and After Effects only where Figma has nothing to offer, which means the timeline, keyframes and easing.

The editor also lays the foundation for the AI agent planned for P6. Every change goes through one command API, and that API is serialisable, validated, undoable, groupable into transactions and has a headless render.

## Goals

- **Figma-like editing on top of the P1 feature set.** Shapes, pen paths, groups, fill/stroke/gradients, opacity, blend, clip, trim/dash, images.
- **Animation authoring.** Animations, keyframes on every animatable property, interpolation (hold/linear/cubic/elastic/spring), a graph editor for cubic easing, playback and scrubbing.
- **A path in from Figma.** Import SVG (Figma "Copy as SVG" / "Export SVG") by file, drag-drop or paste.
- **Faithful preview.** The viewport renders the core's own draw list, so what the designer sees is what every runtime plays.
- **Save and export.** Save `.vbie.json` with an `editor` block; export binary `.vbie`.
- **AI foundations.** Commands are plain data with a generated JSON schema, transactions support preview/commit/rollback, `render_frame` produces a PNG headlessly, and the document can be summarised in compact JSON.

## Non-goals (P2)

- State machine, listeners and interactive preview (P3); text, bones and mesh (P4).
- Direct import from Figma via its API, an asset library, comments, sharing, collaboration and a backend (P5).
- The AI chat panel and gateway (P6). P2 ships only the foundations listed above.
- WebGL viewport. Canvas2D replay from `@vbie/web` is enough for P2.
- Multiple artboards in the UI. The file format keeps supporting them, but the editor edits the first artboard and offers to resize it. (Call: one artboard keeps P2 within scope. The layer tree already shows the artboard as the root, so adding more later is additive.)
- Alpha masks, which the P1 design moved to P2. Call: masks need a new opcode/format work on every runtime and are not needed for loading/success animations, so they move to P3. This is recorded in the P2 ADR.

## Anti-goals

- **Editor-only logic for anything a runtime or the AI agent also needs.** Geometry, bounds, hit testing, validation, SVG conversion and keyframe insertion live in Rust.
- **Document state copied into React and edited there.** React holds only UI state (tool, selection, zoom, panel layout) and read-only snapshots.
- **A second file format.** The editor file is format v1 JSON plus an ignored `editor` block.
- **Changing what a P1 file plays like.** Runtime additions are additive only, and the P1 goldens stay byte-identical.

## Approaches considered

1. **Document in TS, core only for preview.** Rejected. It duplicates validation and geometry, and the AI agent and CLI would have no command API.
2. **Document in Rust/WASM, with commands as JSON across the boundary (chosen).** This follows parent spec §7. One crate, `vbie-editor-core`, owns the document, commands, history and queries. `vbie-editor-wasm` exposes it, and the React app is a thin shell.
3. **Fine-grained WASM bindings per command (typed wasm-bindgen methods).** Rejected. Every new command would need a binding change, and commands would not be plain data for the agent.

## Architecture

```
editor/ (Vite + React + TS)           UI state, tools (pointer state machines), panels
   │  JSON commands / snapshots
vbie-editor-wasm (wasm-bindgen)       thin: JSON in, JSON/bytes out, draw list view (ADR-0005)
vbie-editor-core                      Document, Command, apply→inverse, Transaction, History,
   │                                  queries (tree, props, bounds, hit test, summary), SVG import,
   │                                  keyframe ops, schema of commands
vbie-runtime / vbie-format / vbie-draw / vbie-raster   (existing; small additive APIs)
```

### Crate placement and dependencies

- `vbie-editor-core` depends on `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw` and `vbie-raster` (for `render_frame`).
- `vbie-editor-wasm` depends on `vbie-editor-core`.
- No runtime crate depends on the editor crates.
- Neither editor crate goes into the runtime WASM, so `@vbie/web` does not grow.

### Document model

The editable document is `vbie_format::Document`, the flat object list, plus an id → index map.

- **Ids.** New ids are `max + 1`.
- **Editor block.** The `editor` block is a JSON value carried through untouched. Call: P2 stores only `{ "version": 1, "selection": [...], "view": {...} }` there.
- **Validation.** `vbie-format` gains a public `validate(&mut Document) -> Result<LoadReport, FormatError>`, which wraps the existing `check`. It runs after every transaction commit. If it fails, the commit rolls back and the error is returned.
- **Preview.** `vbie-runtime` gains `File::from_document(&Document)` and `Instance::seek(animation, time)`. The editor rebuilds the `File` after each document change.
  - Call: a full rebuild per change is the simplest correct choice.
  - Ceiling (marked `ponytail:` in code): large documents during drags. Upgrade path: incremental rebuild per artboard.

### Commands

Commands form a `serde` enum and are serialised as JSON `{ "op": "...", ... }`. Core primitives:

| Command | Inverse |
|---|---|
| `Create { object: {type, id?, parentId, props}, index? }` | `Delete` |
| `Delete { id }` (cascades children and references in a defined order) | `Create` of every removed object, in their original positions |
| `Set { id, key, value }` / `Unset { id, key }` | `Set`/`Unset` of the previous value |
| `Move { id, parentId, index }` (reparent / reorder) | `Move` back |

Property names and type names come from the registry. Keys are accepted by name (`"cornerRadius"`) or by number.

Each command is validated on its own before it is applied:

- the type exists;
- the property is owned by the object's type;
- the value kind matches;
- the parent type is allowed;
- floats are finite.

Compound operations build primitive commands inside one transaction and live in core so the UI and the agent share them:

- `add_shape`, `group` / `ungroup`, `duplicate`
- `set_keyframe(id, key, time, value)`: creates the Animation/KeyedProperty/Keyframe as needed, or updates an existing keyframe at that time.
- `delete_keyframe`, `move_keyframe`, `set_interpolation`
- `import_svg`

### Transactions and history

- `begin()` opens a transaction. Commands apply live, so the preview updates. `commit()` makes the transaction one undo step; `rollback()` restores the document.
- Repeated `Set` on the same `(id, key)` inside one transaction coalesces to the first inverse. A drag is one transaction and one undo step.
- `undo()` / `redo()` operate on steps. A new step clears the redo stack.
- Call: history is capped at 200 steps.
- The agent's "draft transaction, preview, Accept/Reject" flow from §8 is the same mechanism.

### Queries (snapshots for React and the agent)

Every query is JSON:

- `tree()`: id, type, name, children.
- `props(ids)`: values and animated flags, mixed-value aware.
- `bounds(ids, time)`: world-space AABB and the oriented box from runtime geometry.
- `hit_test(x, y, time)`: topmost shape whose filled or stroked geometry contains the point (Call: tolerance 4 screen px is passed in artboard units by the UI).
- `animations()`: keyframes per property.
- `summary()`: compact LLM-oriented JSON.
- `command_schema()`: JSON Schema of `Command`, generated from the serde types plus the registry.

Bounds and hit testing need runtime geometry. `vbie-runtime` gains a read-only `Instance::shapes()` iterator: id, world transform, local path, stroke width. Rendering stays unchanged.

### Headless render

`render_frame(time, w, h) -> PNG bytes` uses `vbie-raster` plus a PNG encoder. The PNG encoder is the `png` crate, which tiny-skia already uses; it is pinned exactly. It is available in WASM and via the CLI's existing `render-png`.

### SVG import

- **Parser.** `usvg`, pinned exactly with default features off and no text. It resolves CSS, `use`, transforms and units, and converts primitives to paths.
- **Mapping.** `g` → Group (with opacity). path → PointsPath + Vertex (cubic). Solid, linear and radial paints map to Fill/Stroke/gradients, and gradient units are mapped to shape-local space. Stroke cap, join, miter and dash map to their equivalents. Clip paths map to ClipPath when their content is one path.
- **Unsupported content.** Masks, filters, patterns, text, images and other unsupported features are skipped and counted in an import report shown to the designer.
- **Shape detection.** Call: when usvg exposes the original rect/ellipse, P2 does not rebuild it, because usvg flattens shapes to paths. Everything imports as paths. Recovering native Rect/Ellipse is P5 (direct Figma import).
- **Result.** One `import_svg` transaction, so one undo step. The imported content goes into a new Group named after the file.
- **CLI.** `vbie import-svg in.svg out.vbie.json`.

## Editor UX (Figma-like)

```
┌ toolbar: ▸Move(V) □Rect(R) ○Ellipse(O) ⬠Polygon/★Star ✎Pen(P) ✋Hand(H) │ file name │ Design|Animate │ Export ┐
├ Layers (left)        ├ Canvas (center)                          ├ Design panel (right)      ┤
│ artboard tree,       │ artboard on grey infinite canvas,        │ X Y W H ⟳ radius          │
│ rename, drag order,  │ selection box + 8 handles + rotate zone, │ opacity, blend            │
│ group/ungroup        │ pen overlay, smart snapping (P2b)        │ Fill + / Stroke + / Effects│
│                      │                                          │ ◆ keyframe toggle per prop │
├ Timeline (bottom): animation tabs │ ▶ play │ playhead ruler │ rows per animated property with ◆ keys │ Graph ┤
```

Navigation and shortcuts match Figma:

- **Navigation.** Scroll pans, ⌘/Ctrl+scroll and pinch zoom, Space-drag pans, ⇧1 zooms to fit, ⇧0 sets 100%, ⇧2 zooms to selection.
- **Selection.** Click selects the top-level layer. ⌘-click selects deep, and double-click enters a group. ⇧ adds to the selection, and marquee-drag selects by area.
- **Transform.** Drag the handles, with ⇧ to keep proportions and ⌥ to resize from the centre. Hover outside a corner to rotate, with ⇧ snapping to 15°. Arrow keys nudge 1 px, or 10 px with ⇧.
- **Edit.** ⌘Z/⇧⌘Z undo/redo, ⌘D duplicate, ⌘G group, ⇧⌘G ungroup, ⌫ delete, ⌘C/⌘V copy and paste (pasting SVG text imports it), Enter/Esc go into and out of a group.

Animation borrows from Rive, because Figma has no equivalent:

- **Design / Animate modes.** In Design mode edits change base values. In Animate mode every edit to an animatable property sets a keyframe at the playhead. The mode toggle is in the toolbar, and in Animate mode the canvas border turns orange.
- **Playback keys.** Space is pan, as in Figma, so playback is on Enter, or K as in After Effects. ← and → step one frame (Call: 60 fps frame grid).
- **Graph editor.** Selecting a segment between two keys opens a cubic-bezier editor with presets (linear, ease, ease-in, ease-out, ease-in-out, plus elastic/spring parameter fields).

Panels use a small set of components in plain CSS with CSS variables, and the theme is dark, like Figma's dark UI. Call: no UI library. Plain React components are enough for a few panels, and dependencies stay small for agent maintenance.

## Editor app structure (`editor/`)

```
editor/src/
  core/        bridge to vbie-editor-wasm (EditorCore class: command, begin/commit, queries, draw)
  store/       UI store (useSyncExternalStore; tool, selection, mode, playhead, viewport) — no document data
  viewport/    camera math, Canvas2D replay of the core draw list (@vbie/web Replayer), overlay drawing
  tools/       one pointer state machine per tool (select/transform, rect, ellipse, polygon, star, pen, hand)
  panels/      layers, design, timeline, graph
  io/          open/save/export (File System Access API with download/upload fallback), SVG import, clipboard
  app/         layout, shortcuts, App.tsx
```

Rules (written in `editor/AGENTS.md`):

- Tools and panels issue commands only through `core/`.
- Geometry math in TS is limited to camera/screen transforms and handle placement.
- Pure modules are tested with Vitest. Components use React Testing Library (jsdom) only where a component holds logic.
- Call: no state library, router or UI kit.

## Testing and done criteria

**Rust (`vbie-editor-core`)**

- Every command: apply, then the inverse restores the document byte-identically.
- Validation errors for each rule.
- Transaction coalescing and history limits.
- Compound ops; bounds and hit-test exact values.
- SVG import against fixtures exported from Figma-like SVGs. These are hand-written, and the expected command output is a JSON golden.
- `render_frame` matches `vbie render-png`.
- Coverage ≥ 90 %, and the threshold also applies to `vbie-editor-core`.

**End-to-end scripted test.** A command script builds `fixtures/loading-success.vbie.json` (spinner arc with a trim-path animation, then a check mark drawn with trim and a scale pop), exports binary, and its draw list and image goldens are added to the P1 conformance suite. Web, Flutter and raster must all agree. This is the machine-checkable version of "a designer builds loading/success".

**Editor**

- Vitest for store, camera, tools state machines, io.
- Build green, `tsc`, eslint.
- A manual walkthrough in the in-app browser, recorded with screenshots in the progress page.

**Unchanged.** All P1 goldens and suites stay green.

## Split (three sequential parts, each with its own plan)

- **P2a — Editor core + shell.**
  - `validate` / `from_document` / `seek` / `shapes()` APIs.
  - `vbie-editor-core`: document, commands, inverse, transactions, history, queries, schema.
  - `vbie-editor-wasm` and its build script.
  - `editor/` scaffold with the Figma-like layout.
  - Viewport with zoom/pan, open/save/export, selection with move/resize/rotate, and a read-only layer tree synced with selection.
  - Undo/redo.
- **P2b — Drawing and properties.**
  - Rect/ellipse/polygon/star tools and the pen tool (create and edit vertices and bezier handles).
  - Layer tree editing: rename, reorder/reparent by drag, group/ungroup, duplicate, delete.
  - Design panel for transform, fill/stroke (solid, linear, radial, stops), opacity, blend, corner radius, trim/dash.
  - SVG import (file, drop, paste), copy/paste, snapping to pixel grid and object edges.
- **P2c — Animation and AI foundations.**
  - Animation list (create, rename, duration, loop, speed) and Design/Animate modes.
  - Timeline with keyframe rows (select, drag, delete, multi-select), playback and scrubbing.
  - Interpolation per segment, graph editor, `render_frame` in WASM and `summary` / `command_schema`.
  - Loading/success end-to-end fixture and goldens, P2 ADR, results page.

## Constraints (carried over)

- **Toolchains.** Rust stable is pinned; Node 24 and pnpm 11.5.1; Flutter 3.47.2 via FVM.
- **Code rules.** Workspace lints apply, with no `unsafe` outside `vbie-ffi`. No `unwrap` / `expect` outside tests. Errors use `thiserror`.
- **Layering.** Layer rules extended as in Architecture above.
- **Size.** About 400 changed lines per task, excluding generated files, goldens and lockfiles.
- **Dependencies.** New dependencies use exact pinned versions at least two weeks old.
- **Commits.** Conventional commits, local only, never under `.superpowers/`.
- **Progress page.** `docs/progress/2026-12-09-p2-progress.html` is updated after every task.

## Left to the builder

- Exact Rust and TS type names and the file splits within the stated crates and folders.
- Test names beyond those each plan pins.
- Visual details of the panels within the Figma-like layout.
- usvg and png versions (pinned exactly).
- Contents of the SVG import fixtures.
