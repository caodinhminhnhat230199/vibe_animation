# vbie P2b — Drawing and properties Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A designer draws rectangles, ellipses, polygons, stars and pen paths, edits path vertices, restructures the layer tree (rename, drag, group, ungroup, duplicate, delete, copy/paste), edits transform, opacity, blend, corner radius, fills, strokes, gradients, trim and dash in a Figma-like design panel, snaps to pixels and objects, and imports SVG from a file, a drop or the clipboard; every document change goes through core commands shared with the future AI agent.

**Architecture:** `vbie-editor-core` gains compound commands (`addShape`, `addPath`, `place`, `group`, `ungroup`, `duplicate`, `paste`, `setSize`), nested `create`, the queries `shape`, `path`, `snapTargets` and `copy`, artboard-clipped hit testing, and an SVG importer on `usvg` (also used by a new `vbie import-svg` CLI command). Compound commands expand into primitive commands inside `Editor::apply`, so each one is a single undo step. The editor app adds one pointer state machine per new tool (shape, pen, vertex edit), a pure snapping module, editable layers and design panels built on one numeric field and one live-edit helper, and clipboard/drop/file SVG import.

**Tech Stack:** Rust (edition 2024, workspace serde/serde_json/thiserror, wasm-bindgen 0.2), `usvg` `=0.50.0` (new), TypeScript 5.9, React `19.3.1`, Vite `7.3.8`, Vitest `3.2.7`, jsdom `31.0.1`, `@testing-library/react` `16.3.3` (all already in `editor/package.json`).

**Spec:** `docs/superpowers/specs/2026-12-09-vbie-p2-design.md` (section "Split", part **P2b — Drawing and properties**; also Commands, Queries, SVG import, Editor UX, Editor app structure, Testing, Constraints). Builds on `docs/superpowers/plans/2026-12-09-vbie-p2a-editor-core.md` (its Contracts and Calls still hold unless changed below). Ledger of P2a rulings and deferred items: `.superpowers/sdd/2026-12-09-vbie-p2a-editor-core/progress.md`.

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml`; Node 24, pnpm 11.5.1. Run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.
- Workspace lints apply: `unsafe_code = "forbid"`, clippy `unwrap_used`/`expect_used` deny (allowed in tests). Errors are `thiserror` enums. No panic path reachable from command/query JSON, SVG text, file bytes or pointer input.
- Coverage: `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90`.
- P1 goldens stay byte-identical: `git status --porcelain fixtures/golden fixtures/golden-img` is empty after every task. No runtime crate changes in P2b.
- ≤ ~400 changed lines per task, excluding `pnpm-lock.yaml`, `Cargo.lock`, generated files (`editor/src/wasm/`) and goldens (`core/crates/vbie-editor-core/tests/svg/*.json`); split files beyond ~400 lines.
- Dependencies are exact and published ≥ 2 weeks before 2026-12-10: the only new one is `usvg = { version = "=0.50.0", default-features = false }` in `vbie-editor-core` (0.50.0 is from 2026-11-11; 0.51.0 is 3 days old). Its transitive crates must also be ≥ 2 weeks old: `siphasher` 1.0.5 is from 2026-12-10, so run `cargo update -p siphasher --precise 1.0.4`; check every other crate that Task 4 adds to `Cargo.lock` the same way and pin it down when needed. No new npm dependency.
- Layer rules (`AGENTS.md`, `core/AGENTS.md`): `vbie-editor-core` -> `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`, `usvg`; `vbie-cli` -> … plus `vbie-editor-core` (Task 4, Call 20). No runtime crate depends on an editor crate: `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm` and `vbie-cli`.
- Editor rules (`editor/AGENTS.md`): React holds only UI state and read-only snapshots; tools and panels change the document only through `editor/src/core/`; TS geometry is limited to camera/screen transforms, handle math and the snapping comparisons of Call 14. No state library, router or UI kit. Plain CSS with the variables of `editor/src/app/theme.css`.
- After any Rust change the editor needs `scripts/build-editor-wasm.sh` before `pnpm --filter @vbie/editor test|exec tsc --noEmit|build`.
- Conventional commits, local only, on `feat/p2-editor`; never push, never commit `.superpowers/`. Commit with `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`. Stage only the task's files (other agents commit in this repo).
- The controller updates `docs/progress/2026-12-09-p2-progress.html` after each task; implementers do not edit it.

## Calls (decisions this plan makes)

1. **Compound commands are `Command` variants expanded in core.** `Editor::apply` expands each compound command into primitive commands (`create` with explicit ids, `move`, `set`, `unset`, `delete`) against the live document, resolving and applying them one at a time, so later primitives see earlier ones. A whole `apply` batch stays atomic and outside a transaction is one undo step. `transform`, `place` and `setSize` read world matrices from the preview (rebuilt mid-batch when earlier records exist, as `transform` does today).
2. **`create` takes nested `children`.** Each child is a `NewObject` without `parentId` (else `badCommand`, message `a child object takes its parent from the tree`). An omitted id is the next free id at that moment (depth-first, file order). This is how panels add a Fill with its SolidColor, a Dash with its segments, or swap a paint in one step.
3. **`created` lists roots only.** `create` → the root id; `addShape`/`addPath` → the Shape id; `group` → the Group id; `duplicate`/`paste` → the new root ids in order; `place`/`ungroup`/`setSize` → nothing.
4. **`addShape` uses Figma defaults.** `rect: [x, y, w, h]` is the box in the parent's space (negative w/h normalized). Geometry is centered on the Shape origin, so Shape `x, y` = box center and the geometry gets `width = |w|`, `height = |h|`. Polygon writes `points: 3`; Star writes `innerRadius: 0.382` (its `points` default is 5). A Fill with SolidColor `#FFD9D9D9` is added. Names are `Rectangle N` / `Ellipse N` / `Polygon N` / `Star N`, where N is 1 + the largest integer `k` among objects named `<Base> k`.
5. **`addPath`.** It needs at least 2 vertices (else `badCommand`, message `a path needs at least two vertices`). Vertices are given in the parent's space. The Shape sits at the center of the anchors' AABB and each Vertex stores its anchor relative to it. A vertex is `vertexKind: "cubic"` iff one of its handles is non-zero, and only non-zero handle components are written. `closed: true` is written only when the path is closed. The path gets a Stroke (`thickness` 1) with SolidColor `#FF000000` and no Fill. The name is `Vector N`.
6. **New nodes go into the first artboard, on top.** The shape and pen tools then select the new node and return to Move. Paste and SVG import target the first artboard too.
7. **`place { ids, parentId, index? }` = reparent keeping world transforms.**
   - Ids are normalized as in `transform`: duplicates and ids under another listed id are dropped. Only Group/Shape/Image are accepted (`notTransformable`).
   - Placement: let `S` be the target parent's children without the placed ids. The placed ids end up contiguous, in their file order, right before `S[index]`, or on top when `index` is omitted or `≥ len(S)`.
   - Transform: each id's local becomes `L' = Pn⁻¹·Po·L`. `Po` and `Pn` are the old and new parent worlds from the preview, read before any move, with identity under an artboard. It is decomposed exactly like `transform` (Call 12 of P2a), so skew is dropped. When the parent does not change, nothing is set. When either parent is not posed, only the move happens.
   - Ceiling: keyframes on `x`/`y`/`rotation`/`scale*` are not rewritten. Animated nodes keep their world only at their base pose.
8. **`group { ids }` / `ungroup { ids }`.**
   - Group: the new Group (identity transform, name `Group N` as in Call 4) is created in the parent of the topmost id (highest flat position), at that id's sibling index. The ids are then `place`d into it keeping world. An empty `ids` → `badCommand`, message `group needs at least one node`.
   - Ungroup: for each listed Group, its node children are `place`d into the group's parent at the group's sibling index, keeping world, and the group is deleted. Its opacity, ClipPath and keyframes go with it. Non-Group ids are ignored, with no error and no step.
9. **`copy` / `paste` / `duplicate` share one clip format.**
   - Format: `{"vbie":"nodes","version":1,"objects":[NewObject…]}`, one tree per normalized root. Each object keeps its original `id` as a local key and has no `parentId`. Keyframes and animations are not copied.
   - `copy` re-expresses each root's transform in artboard space, with the same values `place` into the first artboard would set, so a paste under the artboard lands where the original appears.
   - `paste { parentId, objects, index? }` gives every object a fresh id (depth-first). An `id`-kind property that points inside the clip is remapped. One that points to an object still in the document is kept. Otherwise it is dropped when optional, and its holder (with its subtree) is skipped when required.
   - `duplicate { ids }` = copy without re-expression plus paste into the same parent, right above each original (sibling index + 1), with the same name.
10. **`setSize { ids, width?, height? }`.** Sizes are the displayed `bounds` obb width/height in artboard units. They must be finite (`nonFinite`, key `width`/`height`) and `> 0` (`badCommand`, message `size must be positive`). An omitted side is unchanged. Two cases:
    - Exactly one id that is a Shape whose only geometry child is a Rect, Ellipse, Polygon or Star: that geometry's `width`/`height` are multiplied by `new / obb` and the Shape's `x, y` shift so that obb corner 0 stays put.
    - Otherwise: a `transform` scaling by `new / obb` per axis along the obb axes about obb corner 0. A zero obb side keeps factor 1.
11. **New queries** (`shape`, `path`, `snapTargets`, `copy`; Contracts):
    - `shape` reports the paint the runtime uses (the last SolidColor/LinearGradient/RadialGradient child) and, for effects, the first TrimPath and Dash under each Stroke.
    - `path` reports the shape's world matrix and its PointsPaths.
    - A non-Shape id → the new error `notShape`.
12. **Hit testing is clipped to the artboard** (P2a deferral). `hitTest` returns `null` outside `[0, 0, w, h]`. `inRect` intersects each top-level box with the artboard rect before testing, so nodes wholly outside are never marquee-selected.
13. **SVG import** (`svg.rs`, `Editor::import_svg`):
    - Parsing: `usvg::Tree::from_str` with both image href resolvers returning `None`, so it reads no files and decodes nothing.
    - Structure: `tree.root()` becomes one root Group named after the file, in the first artboard on top, at `x, y = at` (written only when non-zero). Every nested usvg Group becomes a Group (name = SVG id when non-empty; `opacity` when < 1; identity transform). Every visible usvg Path becomes a Shape (name = SVG id, else `Vector`) holding one PointsPath per subpath with ≥ 2 vertices.
    - Geometry: the path is baked with its absolute transform relative to the root, the Shape is centered as in Call 5, and quads are raised to cubics. A closing point equal to the first point is merged, its incoming handle going to the first vertex. Coordinates are rounded to 1/1000, and stroke widths and dash lengths are scaled by `√|det|` of the transform.
    - Paints: fill (rule, opacity folded into alpha) and stroke (cap, join, miter, dash array + offset → Dash/DashSegment). Linear/radial gradients get their points mapped by abs·gradient transform into shape-local space, with the radius scaled by `√|det|`; focal point and spread are ignored. Stop opacity and paint opacity are folded into the stop alpha. Paint order puts the Fill before the Stroke, or the reverse for `paint-order: stroke`.
    - Clip: a group clip-path whose root holds exactly one Path becomes a paintless Shape named `Clip` (first child of the Group) plus a `ClipPath { sourceId }` with that path's rule.
    - Skipped and counted under `skipped`: `clipPath` (any other clip), `mask` (content kept), `filter` (per group, content kept), `pattern` (paint dropped), `image` and `text` (both counted by scanning the source for `<image` / `<text` tags, since usvg without the text feature and without resolvers drops them).
    - A path whose baked coordinates are not finite is skipped silently. Malformed XML → the new error `badSvg`; no artboard → the new error `noArtboard`.
14. **Snapping is UI feedback computed in TS** (`tools/snap.ts`), from the core's `snapTargets` AABBs. The agent does not snap, and a move stays at one WASM transform call. Snapping applies to moving, to resizing an axis-aligned box and to shape creation.
    - Threshold: 4 screen px.
    - Moving: the box's x0/cx/x1 snap to each target's x0/cx/x1 (same for y), taking the smallest |delta| per axis (ties: earlier target, then x0 < cx < x1).
    - Pixel grid: an axis without an object snap rounds the box's x0/y0, or the point, to a whole pixel.
    - ⌘/Ctrl held during the drag disables all snapping.
    - Guides are 1 px `#f24822` lines spanning the box and the target.
15. **Pen tool**:
    - The whole session is one transaction, re-applied from the start on every change (P2a Call 13): `rollback(); begin(); apply([addPath{…all vertices}])`.
    - Click adds a straight vertex. Drag sets that vertex's `out = drag`, `in = −drag`. Clicking within 6 screen px of the first vertex (with ≥ 2 vertices) closes and finishes.
    - Enter or Esc finishes. A session with < 2 vertices creates nothing.
    - The Viewport calls the new `Tool.finish()` before any non-camera shortcut, on tool change and on unmount, so no transaction is left open.
16. **Path edit mode** (`ui.editing`):
    - Entry: double-click on a selected Shape that has a PointsPath.
    - Anchors and the handles of every cubic vertex are shown and draggable.
    - Dragging a handle mirrors the opposite handle (angle and length) unless ⌥ is held. Each drag is one undo step.
    - ⌫/Delete removes the selected vertex. When only 2 vertices remain, the whole Shape is deleted and edit mode ends.
    - Enter, Esc or a click on empty canvas leaves. Converting straight ↔ cubic is not in P2b.
17. **Select tool refinements** (P2a deferrals):
    - Click without drag inside a multi-selection narrows to the top-level node under the pointer.
    - ⇧-drag locks the move to the dominant axis.
    - Double-click selects one level deeper in the hit chain (spec "double-click enters a group"), or enters path edit mode per Call 16.
    - The Viewport offers keys to the active tool before shortcuts, so ⌫ deletes a vertex in edit mode.
    - Shortcuts keep ignoring editable targets.
18. **Design panel**:
    - Scope: fields act on the whole selection.
    - X/Y: `transform` by the delta to obb corner 0. Rotation: `transform` rotating about the obb center to the displayed Figma-sign degrees (P2a Call 24). W/H: `setSize`.
    - Opacity is shown in % (Group/Shape/Image). Blend is a `<select>`, only when every selected id is a Shape. Corner radius is shown only for one selected Shape whose single geometry is a Rect/Polygon/Star.
    - Committing: typing commits on Enter or blur as one `apply`. Scrubbing the label is one transaction through `LiveEdit`, whose command builder runs after each rollback, so deltas are computed from the start state. The scrub step is 1 unit/px (×10 with ⇧); Esc or pointer-cancel rolls back.
19. **Paint and effects sections act on exactly one selected Shape** (else hidden):
    - Fills and strokes are listed top first, as Figma does.
    - Changing the paint type replaces the paint child (delete + nested create, one step). The new paint takes `shape.box` defaults: linear `(x0, cy) → (x1, cy)`; radial center `(cx, cy)`, radius `max(w, h)/2`; stops `[0: color, 1: color with alpha 0]`, color = current solid color or first stop. Without a box, ±50 is used.
    - Gradient start/end/center/radius are not editable in P2b (no on-canvas gradient handles); stops are.
    - Trim and Dash edit the first Stroke. Trim start/end/offset are shown in %. Dash shows dash = segment 0, gap = segment 1 and offset in px; a new Dash has segments `[10, 10]`.
20. **`vbie-cli` depends on `vbie-editor-core`** for `vbie import-svg in.svg out.vbie.json`, a deviation from P2a's "only `vbie-editor-wasm` depends on the editor core". The spec puts SVG conversion in `vbie-editor-core` and the CLI command in P2b. The CLI writes a new document: the artboard is named after the file stem and sized to the SVG, and skipped items are printed as `warning: skipped <n> <key>` on stderr.
21. **`import_svg` is an `Editor` method (+ WASM `import_svg`), not a JSON `Command`**, because it returns a report that `apply`'s `{created}` cannot carry. It is still one compound transaction in core, shared by UI and CLI. A JSON command form can be added for the agent in P6.
22. **Clipboard**:
    - ⌘C/⌘V use the DOM `copy`/`paste` events (`clipboardData`, no permission prompt), ignored in editable targets.
    - Pasted text that trims to start with `<svg` or `<?xml` imports as SVG (name `SVG`). A vbie clip JSON pastes nodes in place. Anything else is ignored.
    - Import results and errors show in a toast (`ui.toast`, cleared after 4 s).
23. **Layers panel**:
    - Rename: double-click a row → inline input. Enter/blur sets `name` (an empty or unchanged value sets nothing); Esc cancels.
    - Drag: HTML5 drag and drop. Dragging a selected row moves the whole selection, else just that row, via `place`. Drop zones: on a Group/Artboard row the top quarter is above, the bottom quarter below and the middle half into; on other rows the top half is above, the bottom half below. The Artboard row accepts only "into". The indicator is a 2 px accent line, or an accent outline for "into".
    - Collapse: a chevron per row with children. The state is local, and every row starts expanded.
    - Structural shortcuts: ⌘G group, ⇧⌘G ungroup, ⌘D duplicate, ⌫/Delete delete. Each uses the selection without ids nested under other selected ids.
24. **Toolbar**: Move (V), Rectangle (R), Ellipse (O), a native `<select>` for Polygon/Star (no default key, as in Figma), Pen (P), Hand (H), and Import SVG (⇧⌘K).

## Contracts (shared by every task)

### Command JSON additions (`apply` takes a JSON array; P2a commands unchanged)

```jsonc
{ "op": "create", "object": { "type": "Fill", "parentId": 2, "children": [ { "type": "SolidColor", "props": { "color": "#FFD9D9D9" } } ] } }  // T1
{ "op": "addShape", "parentId": 1, "kind": "rect" | "ellipse" | "polygon" | "star", "rect": [x, y, w, h], "index": 0 /*opt*/ }   // T1
{ "op": "addPath", "parentId": 1, "vertices": [ { "x": 0, "y": 0, "inX": 0, "inY": 0, "outX": 0, "outY": 0 } ], "closed": false /*opt*/, "index": 0 /*opt*/ }  // T1, handle keys optional (0)
{ "op": "place", "ids": [2, 8], "parentId": 1, "index": 0 /*opt*/ }      // T1
{ "op": "group", "ids": [2, 8] }                                          // T2
{ "op": "ungroup", "ids": [8] }                                           // T2
{ "op": "duplicate", "ids": [2] }                                         // T2
{ "op": "paste", "parentId": 1, "objects": [NewObject…], "index": 0 /*opt*/ }  // T2
{ "op": "setSize", "ids": [2], "width": 120 /*opt*/, "height": 50 /*opt*/ }    // T3
```

Result: `{ "created": [...] }` per Call 3. Unknown fields are rejected (`badCommand`).

### Query JSON additions

| query | result |
|---|---|
| `{"query":"copy","ids":[2]}` (T2) | `{"vbie":"nodes","version":1,"objects":[NewObject…]}` (Call 9) |
| `{"query":"shape","id":2}` (T3) | `ShapeInfo` below |
| `{"query":"path","id":2}` (T3) | `{"world":[a,b,c,d,tx,ty] \| null,"paths":[{"id":3,"closed":false,"vertices":[{"id":4,"x":-30,"y":25,"inX":0,"inY":0,"outX":0,"outY":0,"cubic":false}]}]}` (world `null` when not posed) |
| `{"query":"snapTargets","exclude":[2],"time":0}` (T3) | `[[0,0,w,h], [x,y,w,h]…]` — the first artboard's rect, then the AABB of each top-level node (file order) that is not excluded and has no excluded descendant; `[]` without an artboard |

```jsonc
// ShapeInfo — values are stored or registry defaults; colors "#AARRGGBB"; enums by name
{ "box": [x0, y0, x1, y1] | null,                     // geometry bounds in shape-local space
  "geometry": [ { "id": 3, "type": "Rect" } ],        // Rect/Ellipse/Polygon/Star/PointsPath children, file order
  "fills":   [ { "id": 4, "index": 1, "fillRule": "nonzero", "paint": Paint | null } ],   // index: among all the Shape's children
  "strokes": [ { "id": 38, "index": 2, "thickness": 6, "cap": "butt", "join": "miter", "miterLimit": 4, "paint": Paint | null,
                 "trim": { "id": 7, "start": 0, "end": 0.6, "offset": 0.5, "mode": "sequential" } | null,
                 "dash": { "id": 18, "offset": 0, "segments": [ { "id": 19, "length": 20 } ] } | null } ] }
// Paint
{ "id": 5, "type": "SolidColor", "color": "#FF3B5BDB" }
{ "id": 39, "type": "LinearGradient", "startX": -35, "startY": 0, "endX": 35, "endY": 0, "stops": [ { "id": 40, "position": 0, "color": "#FFF59F00" } ] }
{ "id": 33, "type": "RadialGradient", "centerX": 0, "centerY": 0, "radius": 35, "stops": [ … ] }   // stops in file order
```

### Errors (new `EditError` variants)

| variant | `code()` | Display |
|---|---|---|
| `NotShape(u32)` (T3) | `notShape` | `object {0} is not a Shape` |
| `BadSvg(String)` (T4) | `badSvg` | `cannot read SVG: {0}` |
| `NoArtboard` (T4) | `noArtboard` | `the document has no artboard` |

### Rust API additions

```rust
// command.rs (T1–T3); variant fields are camelCase in JSON (`#[serde(rename = "parentId")]` as in Move)
pub enum Command { /* P2a variants */,
    AddShape { parent_id: u32, kind: ShapeKind, rect: [f32; 4], index: Option<usize> },
    AddPath { parent_id: u32, vertices: Vec<VertexIn>, closed: bool /*default false*/, index: Option<usize> },
    Place { ids: Vec<u32>, parent_id: u32, index: Option<usize> },
    Group { ids: Vec<u32> }, Ungroup { ids: Vec<u32> }, Duplicate { ids: Vec<u32> },
    Paste { parent_id: u32, objects: Vec<NewObject>, index: Option<usize> },
    SetSize { ids: Vec<u32>, width: Option<f32>, height: Option<f32> },
}
#[serde(rename_all = "camelCase")] pub enum ShapeKind { Rect, Ellipse, Polygon, Star }
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VertexIn { pub x: f32, pub y: f32, #[serde(default)] pub in_x: f32, pub in_y: f32, pub out_x: f32, pub out_y: f32 }  // all handle fields default 0
pub struct NewObject { /* P2a fields */, #[serde(default)] pub children: Vec<NewObject> }
// NewObject serializes compactly: `id`/`parentId` skipped when None, `props`/`children` skipped when empty.

// svg.rs (T4)
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportReport { pub width: f32, pub height: f32, pub paths: u32, pub skipped: BTreeMap<&'static str, u32> } // only non-zero keys
pub fn svg_commands(svg: &str, name: &str, first_id: u32, parent: u32, at: [f32; 2]) -> Result<(Vec<Command>, ImportReport), EditError>;
impl Editor { pub fn import_svg(&mut self, svg: &str, name: &str, at: [f32; 2]) -> Result<(u32, ImportReport), EditError>; } // one undo step; returns the root Group id
```

### WASM API addition (T4)

`pub fn import_svg(&mut self, svg: &str, name: &str, x: f32, y: f32) -> Result<String, JsError>` → `{"id":2,"report":{"width":100.0,"height":50.0,"paths":1,"skipped":{}}}`.

### TS API additions (`editor/src/core/`, T3 unless noted)

```ts
// types.ts
export type ShapeKind = 'rect' | 'ellipse' | 'polygon' | 'star';
export interface NewObject { type: string | number; id?: number; parentId?: number; props?: Record<string, JsonValue>; children?: NewObject[] }
export interface VertexIn { x: number; y: number; inX?: number; inY?: number; outX?: number; outY?: number }
export type Command =
  | { op: 'create'; object: NewObject; index?: number }             // replaces P2a's create row
  | /* P2a delete, set, unset, move, transform */
  | { op: 'addShape'; parentId: number; kind: ShapeKind; rect: Rect; index?: number }
  | { op: 'addPath'; parentId: number; vertices: VertexIn[]; closed?: boolean; index?: number }
  | { op: 'place'; ids: number[]; parentId: number; index?: number }
  | { op: 'group'; ids: number[] } | { op: 'ungroup'; ids: number[] } | { op: 'duplicate'; ids: number[] }
  | { op: 'paste'; parentId: number; objects: NewObject[]; index?: number; source?: string }   // source: Controller addendum
  | { op: 'setSize'; ids: number[]; width?: number; height?: number };
export interface Clip { vbie: 'nodes'; version: 1; source: string; objects: NewObject[] }
export interface StopInfo { id: number; position: number; color: string }
export type PaintInfo =
  | { id: number; type: 'SolidColor'; color: string }
  | { id: number; type: 'LinearGradient'; startX: number; startY: number; endX: number; endY: number; stops: StopInfo[] }
  | { id: number; type: 'RadialGradient'; centerX: number; centerY: number; radius: number; stops: StopInfo[] };
export interface TrimInfo { id: number; start: number; end: number; offset: number; mode: 'sequential' | 'synchronized' }
export interface DashInfo { id: number; offset: number; segments: { id: number; length: number }[] }
export interface StrokeInfo { id: number; index: number; thickness: number; cap: 'butt' | 'round' | 'square'; join: 'miter' | 'round' | 'bevel'; miterLimit: number; paint: PaintInfo | null; trim: TrimInfo | null; dash: DashInfo | null }
export interface ShapeInfo { box: [number, number, number, number] | null; geometry: { id: number; type: string }[]; fills: { id: number; index: number; fillRule: 'nonzero' | 'evenodd'; paint: PaintInfo | null }[]; strokes: StrokeInfo[] }
export interface VertexInfo { id: number; x: number; y: number; inX: number; inY: number; outX: number; outY: number; cubic: boolean }
export interface PathInfo { world: Matrix | null; paths: { id: number; closed: boolean; vertices: VertexInfo[] }[] }
export interface ImportReport { width: number; height: number; paths: number; skipped: Record<string, number> }   // T4

// editor-core.ts — EditorCore gains
shape(id: number): ShapeInfo;
path(id: number): PathInfo;
snapTargets(exclude: number[], time?: number): Rect[];
copy(ids: number[]): Clip;
importSvg(svg: string, name: string, at?: Pt2): { id: number; report: ImportReport };   // T4; notifies subscribers
```

### TS UI contracts (final shape; the owning task adds each piece)

```ts
// store/ui.ts
export type ToolName = 'select' | 'hand' | 'rect' | 'ellipse' | 'polygon' | 'star' | 'pen';   // T5
export interface UiState { tool: ToolName; selection: number[]; camera: Camera; fileName: string; status: string;
  editing: number | null;   // T7: Shape in path edit mode
  toast: string;            // T12: '' = none
}
// tools/tool.ts — Tool gains
finish?(): void;                 // T6: end a multi-gesture session, committing its work
dblclick?(p: PointerIn): void;   // T7
// app/shortcuts.ts — Action gains (T5, T6, T9, T12)
'toolRect' (r) | 'toolEllipse' (o) | 'toolPen' (p) | 'group' (mod+g) | 'ungroup' (mod+shift+g) | 'duplicate' (mod+d)
| 'delete' (Backspace or Delete, no modifiers; matched on key.toLowerCase() 'backspace' | 'delete') | 'importSvg' (mod+shift+k)
// tools/handles.ts — gains
export function invert(m: Matrix): Matrix | null;        // T7
export function mapPoint(m: Matrix, p: Pt2): Pt2;       // T7
export function rotateAbout(c: Pt2, angle: number): Matrix;  // T10, radians, clockwise on screen (positive = our rotation sign)
// core/live.ts (T10 as panels/live.ts; moved and extended in the final fix wave)
export type Phase = 'preview' | 'commit';
export function commitOpen(keep?: LiveEdit): void;     // commits every open LiveEdit but `keep` (edit() calls it)
export class LiveEdit {
  constructor(core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>);
  readonly open: boolean;
  change(build: () => Command[], phase: Phase): number[];  // preview: [rollback if open]; begin; apply(build()). commit: open ? (rollback; begin; apply(build()); commit) : apply(build())
  drag(cmds: Command[]): void;                             // tool drags: as preview, but a rejected batch keeps the last valid one
  commit(): void;                                          // commit if open
  cancel(): void;                                          // rollback if open
}
```

Colors: accent `#0d99ff`, snap guides `#f24822`, default fill `#FFD9D9D9`, default stroke `#FF000000`.

### Controller addendum

Rulings made during execution; they bind like the contracts above.

- Clip identity (after Task 2): `Editor` has `clip_source: String` (default ""), set via wasm `set_clip_source(s)` / TS `EditorCore.setClipSource(s)`. The editor app calls it with `crypto.randomUUID()` after every open and new document. The `copy` query output includes `"source"`; the `paste` command takes an optional `"source"` (the clip's). `paste` keeps a reference to an object outside the clip only when the clip's `source` is non-empty and equals the editor's `clip_source`; otherwise such references are dangling (optional ones dropped, a required one skips its holder). Pruning runs in O(n) (final fix wave): clip text is untrusted.
- Copy roots are emitted in document (z) order, not selection order.
- UI mutations outside tools (after Task 9): every document mutation started from a panel, toolbar button or App shortcut goes through the App-level `edit(run, own?)` helper (`editor/src/app/edit.ts`, `makeEdit(ui, finish)`), which first calls the current tool's `finish()`, then commits every open LiveEdit but `own` (final fix wave), then runs the mutation, and shows an `EditorError` in `ui.status` (other errors rethrow). Live panel edits pass their LiveEdit as `own`.
- Mixed numeric fields (after Task 10): scrubbing a field whose value is Mixed (`null`) applies a relative delta per object — `onChange(v, phase, { delta })`, the builder sets each id to `clamp(own_i + delta)` read from the start state; typing a value into a Mixed field sets every object to that value. Applies to every later Mixed field (fill/stroke opacity, thickness, trim, dash).
- Path edit delete (final fix wave): deleting a vertex of a 2-vertex subpath deletes only that PointsPath when the Shape has other subpaths, and the whole Shape only for its last subpath.

## Review Focus

1. Restructuring nested, rotated or scaled content (place, group across parents, ungroup a rotated group, paste from inside a group) must keep what the designer sees. Covered by T1 `place_keeps_world_transform`, T2 `group_across_parents_keeps_world`, `ungroup_lifts_children_keeping_world` and `copy_and_paste_keep_world_position`.
2. Copying, pasting or duplicating objects with references (a Shape that is its own clip source, a ClipPath whose source is outside the copy or was deleted since) must never produce a document that fails validation at commit. Covered by T2 `paste_remaps_keeps_or_drops_references`.
3. Hostile or odd SVG (malformed XML, empty `<svg/>`, text only, a one-point path, `scale(0)` and non-finite transforms, a huge viewBox) must import cleanly or fail with `badSvg`, never panic or leave an invalid document. Covered by T4 `odd_svgs_import_or_fail_cleanly`.
4. A long-lived pen session interrupted by a shortcut (⌘Z), a tool switch or unmount must leave no open transaction (the next undo would fail with `transactionOpen`). Covered by T6 `finish_commits_an_open_session`, `escape_with_one_vertex_creates_nothing`, plus the T6 in-browser check of ⌘Z mid-path.
5. Numeric field edge input (empty, `abc`, a mixed value, W/H ≤ 0 or overflowing, a scrub ended by Esc or pointer-cancel) must not commit garbage or leave a transaction open. Covered by T3 `set_size_rejects_bad_sizes`, T10 `invalid_text_reverts_without_commit` and `scrub_cancel_rolls_back`.

---

## File Structure

```
core/crates/vbie-editor-core/src/{command.rs, editor.rs, transform.rs, lib.rs}, src/compound.rs, src/place.rs, tests/compound.rs      # T1
core/crates/vbie-editor-core/src/{command.rs, lib.rs}, src/structure.rs, src/clip.rs, src/query.rs, tests/structure.rs                 # T2
core/crates/vbie-editor-core/src/{query.rs, error.rs, command.rs}, src/inspect.rs, src/size.rs, tests/inspect.rs                       # T3
editor/src/core/{types.ts, editor-core.ts}, editor/test/editor-core.test.ts                                                            # T3
core/crates/vbie-editor-core/{Cargo.toml, src/svg.rs, src/svg_paint.rs, tests/svg.rs, tests/svg/*.svg, tests/svg/*.json}, core/Cargo.lock  # T4
core/crates/vbie-editor-wasm/src/lib.rs, core/crates/vbie-cli/{Cargo.toml, src/main.rs, tests/cli.rs}, AGENTS.md, core/AGENTS.md        # T4
editor/src/core/{types.ts, editor-core.ts}                                                                                              # T4
editor/src/{tools/shape.ts, store/ui.ts, app/shortcuts.ts, app/Toolbar.tsx, app/App.tsx, app/theme.css}, editor/test/{shape.test.ts, toolbar.test.tsx, shortcuts.test.ts}  # T5
editor/src/{tools/pen.ts, tools/tool.ts, viewport/overlay.ts, viewport/Viewport.tsx, app/*}, editor/test/pen.test.ts                   # T6
editor/src/{tools/vertex.ts, tools/select.ts, tools/handles.ts, viewport/dpr.ts, viewport/Viewport.tsx, app/selection.ts, app/App.tsx}, editor/test/{vertex.test.ts, select.test.ts, handles.test.ts, dpr.test.ts}  # T7
editor/src/{tools/snap.ts, tools/select.ts, tools/shape.ts, viewport/overlay.ts}, editor/test/{snap.test.ts, select.test.ts, shape.test.ts}  # T8
editor/src/{panels/LayersPanel.tsx, panels/layers.ts, app/App.tsx, app/selection.ts, app/shortcuts.ts, app/theme.css}, editor/test/{layers.test.tsx, layers-model.test.ts, shortcuts.test.ts}  # T9
editor/src/{panels/live.ts, panels/NumberField.tsx, panels/design.ts, panels/DesignPanel.tsx, tools/handles.ts, app/App.tsx}, editor/test/{live.test.ts, number-field.test.tsx, design.test.ts, design-panel.test.tsx}  # T10
editor/src/{panels/paint.ts, panels/ColorField.tsx, panels/PaintSection.tsx, panels/DesignPanel.tsx}, editor/test/{paint.test.ts, paint-section.test.tsx}  # T11
editor/src/{panels/EffectsSection.tsx, io/clipboard.ts, io/files.ts, app/Toast.tsx, app/App.tsx, app/Toolbar.tsx, viewport/Viewport.tsx}, editor/test/{effects-section.test.tsx, clipboard.test.ts, files.test.ts}  # T12
```

---

### Task 1: Nested `create`, `addShape`, `addPath` and `place`

**Files:**
- Create: `core/crates/vbie-editor-core/src/{compound.rs, place.rs}`, `core/crates/vbie-editor-core/tests/compound.rs`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, editor.rs, transform.rs, lib.rs}`

**Interfaces:**
- Consumes: `resolve`, `apply`, `Resolved` (P2a T2–T3), `transform::expand` and its decomposition (P2a T6), `Preview::instance(..).nodes()`.
- Produces: `NewObject.children`, `Command::{AddShape, AddPath, Place}`, `ShapeKind`, `VertexIn` (Contracts), exported from `lib.rs`.
- Produces (`compound.rs`): `pub(crate) fn expand(doc: &EditDocument, nodes: &[NodeView], cmd: &Command) -> Result<Option<Expansion>, EditError>` with `pub(crate) struct Expansion { pub cmds: Vec<Command>, pub roots: Vec<u32> }`. It returns `None` for primitive commands; nested creates become flat primitive `create`s with explicit ids. `Editor::apply` resolves and applies each expanded command in order and pushes `roots` (or a primitive create's id) to `created` (Calls 1–3).
- Produces (`place.rs`): the `place` expansion (Call 7). It reuses the decomposition extracted from `transform::expand` (one shared helper taking the relative matrix `R = Pn⁻¹·M·Po` and a "pure move" flag, so existing transform tests stay green).
- Produces: a `pub(crate) fn next_name(doc: &EditDocument, base: &str) -> String` (Call 4), used again by T2.

- [ ] **Step 1: Write failing tests** (`tests/compound.rs`, public API; `cmds(json)` = `parse_commands`; floats within `1e-3`; `prop(ed, id, key)` = the `props` query value)
  - `nested_create_assigns_ids_depth_first`: bounce, `create Fill parentId 2 children [{type SolidColor, props {color "#FF00FF00"}}]` → `Ok([14])`; object 15 is a SolidColor with parentId 14; `undo()` → document equals the opened one.
  - `nested_child_rules`: a child with `"parentId": 4` → code `badCommand`, Display `bad command: a child object takes its parent from the tree`; a child with `"id": 50` → object 50 exists under the new parent.
  - `created_lists_roots`: bounce, one batch `[create Fill parentId 2 children [SolidColor], addShape parentId 1 rect [0,0,10,10]]` → `[14, 16]`.
  - `add_shape_rect_builds_shape_geometry_and_fill`: `Editor::new()`, `addShape parentId 1 kind rect rect [10,20,100,50]` → `[2]`; Shape 2 `{parentId 1, name "Rectangle 1", x 60, y 45}`, Rect 3 `{width 100, height 50}`, Fill 4, SolidColor 5 `{color "#FFD9D9D9"}`; `bounds [2]` aabb `[10, 20, 100, 50]`; one `undo()` → document equals `Editor::new()`'s.
  - `add_shape_kinds_names_and_negative_rect`: on a new editor in one test: ellipse rect `[110,70,-100,-50]` → name `Ellipse 1`, x 60, y 45, Ellipse 100 × 50; polygon → Polygon with `points` 3; star → Star with `innerRadius` 0.382 and no stored `points`; then two rects → names `Rectangle 1`, `Rectangle 2`; after setting the first one's name to `Rectangle 7`, the next is `Rectangle 8`. `addShape parentId 2` on bounce (a Shape) → `wrongParent`; rect with `1e39` → `nonFinite`.
  - `add_path_centers_the_shape_and_marks_cubic_vertices`: new editor, vertices `[{x 10,y 10},{x 110,y 10,inX -20,outX 20},{x 110,y 60}]`, `closed true` → `[2]`; Shape 2 `{name "Vector 1", x 60, y 35}`; PointsPath 3 `closed true`; Vertex 4 has exactly the properties `[id, parentId, x -50, y -25]`; Vertex 5 `{x 50, y -25, vertexKind "cubic", inX -20, outX 20}` with no `inY`/`outY` stored; Vertex 6 `{x 50, y 25}`; Stroke 7 `thickness 1`; SolidColor 8 `#FF000000`; no Fill. One vertex → `badCommand`, Display `bad command: a path needs at least two vertices`.
  - `place_keeps_world_transform` (Review Focus 1): groups, `bounds [4]` before; `place [4] parentId 1` → parent of 4 is 1, `children(Some(3))` empty, `children(Some(1))` ends with 4; rotation 0.3, x ≈ 113.402, y ≈ 87.491; `bounds [4]` aabb and obb corners equal the earlier ones (1e-3); one `undo()` restores the document exactly.
  - `place_orders_contiguously_and_keeps_same_parent_values`: groups `place [22, 2] parentId 1 index 0` → `children(Some(1)) == [2, 22, 8, 17, 26]`, 22 still `x 300, y 300` with no new properties; `place [13] parentId 1` → `children(Some(1))` ends `…, 26, 13`, 13 `x 320, y 100`, `children(Some(8)) == [9]`.
  - `place_errors`: groups `place [4] parentId 9` → `wrongParent`; `place [2] parentId 3` → `cycle`; `place [5] parentId 1` → `notTransformable`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL (variants not defined).
- [ ] **Step 3: Implement** per the Interfaces and Calls 1–7. `apply`'s batch atomicity, coalescing and commit validation stay as in P2a.
- [ ] **Step 4: Verify** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, coverage command → PASS; goldens untouched.
- [ ] **Step 5: Commit** `feat(editor-core): add nested create, addShape, addPath and place` (+ Co-Authored-By line).

---

### Task 2: `group`, `ungroup`, `duplicate`, `copy` and `paste`

**Files:**
- Create: `core/crates/vbie-editor-core/src/{structure.rs, clip.rs}`, `core/crates/vbie-editor-core/tests/structure.rs`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, compound.rs, query.rs, lib.rs}`

**Interfaces:**
- Consumes: `compound::expand`/`Expansion`, `place` expansion, `next_name` (T1).
- Produces: `Command::{Group, Ungroup, Duplicate, Paste}` and `Query::Copy { ids: Vec<u32> }` (Contracts; Calls 8–9).
- Produces (`clip.rs`): `pub(crate) fn copy(doc: &EditDocument, nodes: &[NodeView], ids: &[u32], to_artboard: bool) -> Result<Vec<NewObject>, EditError>` (ids normalized as in `transform`, non-node → `notTransformable`) and `pub(crate) fn paste(doc: &EditDocument, parent: u32, objects: &[NewObject], index: Option<usize>) -> Result<Expansion, EditError>` (reference rules of Call 9). `duplicate` = `copy(.., false)` + `paste` per root at sibling index + 1.

- [ ] **Step 1: Write failing tests** (`tests/structure.rs`)
  - `group_wraps_siblings_at_the_topmost_slot`: groups `group [17, 22]` → `[41]`; Group 41 `{parentId 1, name "Group 1"}` with no transform properties; `children(Some(1)) == [2, 8, 41, 26]`; `children(Some(41)) == [17, 22]`; `bounds [17]` and `bounds [22]` unchanged; one `undo()` restores the document.
  - `group_across_parents_keeps_world` (Review Focus 1): groups `group [4, 13]` → the group's parent is 8 at sibling index 1 (`children(Some(8)) == [9, 41]`), `children(Some(41)) == [4, 13]`, `bounds [4]` and `bounds [13]` unchanged (1e-3).
  - `group_errors`: `group []` → `badCommand`, Display `bad command: group needs at least one node`; `group [5]` → `notTransformable`.
  - `ungroup_lifts_children_keeping_world` (Review Focus 1): groups `ungroup [3]` → `[]` created; 4's parent is 2, `children(Some(2)) == [4]`, object 3 gone, `bounds [4]` unchanged, rotation of 4 ≈ 0.3. `ungroup [8]` → `children(Some(1)) == [2, 9, 13, 17, 22, 26]`, 9 `x 300, y 100`, 13 `x 320, y 100`. On a fresh groups editor `ungroup [9]` → no step (`!can_undo()`).
  - `duplicate_copies_subtrees_above_originals`: bounce `duplicate [2]` → `[14]`; 14 Shape `{parentId 1, name "Box", x 100, y 40}`, 15 Rect, 16 Fill, 17 SolidColor `#FF3B5BDB`; `children(Some(1)) == [2, 14]`; 17 objects (no KeyedProperty copied). Groups `duplicate [2]` → `[41]`, `children(Some(1)) == [2, 41, 8, 17, 22, 26]`, 46 objects. `duplicate [5]` → `notTransformable`.
  - `copy_query_shape`: clip fixture `copy [112]` → `vbie "nodes"`, `version 1`, one object: type `Shape`, id 112, props x 250 and y 60, no `parentId`, children types `[Ellipse, ClipPath, Fill]`, the ClipPath's `sourceId` 112, the Fill's only child a SolidColor `#FFE8590C`.
  - `copy_and_paste_keep_world_position` (Review Focus 1): groups clip = `copy [4]`; `paste parentId 1 objects clip.objects` → `[41]`; `bounds [41]` equals `bounds [4]` (1e-3); 41's parent is 1.
  - `paste_remaps_keeps_or_drops_references` (Review Focus 2): clip fixture `paste` of `copy [112]` → `[134]`, ClipPath 136 has `sourceId 134`; `paste` of `copy [119]` → the new ClipPath keeps `sourceId 117`; take `copy [119]`, apply `delete 117`, paste it → the pasted Group has no ClipPath child, and the apply succeeds (commit validation passes). `paste` with `objects: [{"type":"Shape","colour":1}]` → `badCommand`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Calls 8–9.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, coverage command → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): add group, ungroup, duplicate, copy and paste` (+ Co-Authored-By line).

---

### Task 3: `shape`/`path`/`snapTargets` queries, `setSize`, artboard-clipped hit testing, TS bridge

**Files:**
- Create: `core/crates/vbie-editor-core/src/{inspect.rs, size.rs}`, `core/crates/vbie-editor-core/tests/inspect.rs`
- Modify: `core/crates/vbie-editor-core/src/{query.rs, error.rs, command.rs, compound.rs, lib.rs}`, `editor/src/core/{types.ts, editor-core.ts}`, `editor/test/editor-core.test.ts`

**Interfaces:**
- Consumes: `bounds` internals in `query.rs` (expose `pub(crate)` obb/local-box helpers), `transform::expand` (P2a), `compound::expand` (T1).
- Produces: `Query::{Shape { id }, Path { id }, SnapTargets { exclude, time }}`, `Command::SetSize`, `EditError::NotShape` (Contracts; Calls 10–12).
- Produces TS: the Contracts "TS API additions" except `importSvg`/`ImportReport` (T4).

- [ ] **Step 1: Write failing tests** (`tests/inspect.rs`, JSON compared as `serde_json::Value`, floats within 1e-3)
  - `shape_query_lists_geometry_paints_and_effects`: bounce `shape 2` → `{"box":[-50,-25,50,25],"geometry":[{"id":3,"type":"Rect"}],"fills":[{"id":4,"fillRule":"nonzero","paint":{"id":5,"type":"SolidColor","color":"#FF3B5BDB"}}],"strokes":[]}`; paint `shape 30` → fill 32 paint `RadialGradient {id 33, centerX 0, centerY 0, radius 35, stops [{id 34, position 0, color "#FFFFFFFF"}, {id 35, position 1, color "#FF000000"}]}`; paint `shape 36` → stroke `{id 38, thickness 6, cap "butt", join "miter", miterLimit 4, paint LinearGradient {id 39, startX -35, startY 0, endX 35, endY 0, stops [40 @0 "#FFF59F00", 41 @1 "#FF1C7ED6"]}, trim null, dash null}`; paint `shape 58` → fill 60 `paint null`; effects `shape 2` → geometry `[3 Rect, 4 Ellipse]`, stroke 5 trim `{id 7, start 0, end 0.6, offset 0.5, mode "sequential"}`; effects `shape 14` → cap `"round"`, dash `{id 18, offset 0, segments [{id 19, length 20}, {id 20, length 10}]}`; groups `shape 8` → `notShape`, Display `object 8 is not a Shape`; `shape 99` → `unknownId`.
  - `path_query_reports_world_and_vertices`: paint `path 2` → `world [1,0,0,1,40,40]`, `paths [{id 3, closed false, vertices [{id 4, x -30, y 25, inX 0, inY 0, outX 0, outY 0, cubic false}, {id 5, x 0, y -25, …}, {id 6, x 30, y 25, …}]}]`; bounce `path 2` → `paths []`.
  - `snap_targets_skip_the_selection`: groups `snapTargets exclude [8]` → `[[0,0,400,400]]` followed by `bounds [id]`'s aabb for ids 2, 17, 22, 26 in that order; `exclude [4]` also drops 2 (ancestor of 4).
  - `set_size_scales_parametric_geometry`: bounce `setSize [2] width 120` → Rect 3 width 120, Shape 2 x 110, y 40, `bounds [2]` aabb `[50, 15, 120, 50]`; then `setSize [2] height 70` → Rect height 70, y 50, aabb `[50, 15, 120, 70]`; each one undo step.
  - `set_size_scales_other_selections`: groups `setSize [8] width 120` → `bounds [8]` aabb `[280, 80, 120, 40]`; `setSize [9, 22] height 120` → `bounds [9, 22]` aabb `[280, 80, 40, 120]`.
  - `set_size_rejects_bad_sizes` (Review Focus 5): `width 0` → `badCommand`, Display `bad command: size must be positive`; `height -5` → same; `width 1e39` → `nonFinite`, Display `property "width" must be a finite number`; neither width nor height → no step.
  - `hit_test_and_in_rect_are_clipped_to_the_artboard`: new editor, `addShape rect [-50,-50,40,40]` (id 2) and `addShape rect [-20,-20,40,40]` (id 6): `hitTest (-30,-30)` → `null`; `(-10,-10)` → `null`; `(10,10)` → `[6]`; `inRect [-60,-60,55,55]` → `[]`; `inRect [5,5,5,5]` → `[6]`.
  - `editor-core.test.ts` `compound_commands_and_new_queries_through_the_bridge` (skipIf not built): new core; `apply([{op: 'addShape', parentId: 1, kind: 'rect', rect: [10, 20, 100, 50]}])` → `[2]`; `shape(2).geometry` → `[{id: 3, type: 'Rect'}]`; `path(2).paths` → `[]`; `snapTargets([2])` → `[[0, 0, 400, 400]]`; `copy([2]).objects[0].type === 'Shape'`; `shape(1)` throws `EditorError` with code `notShape`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL; `scripts/build-editor-wasm.sh && pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Calls 10–12.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, coverage → PASS; `scripts/build-editor-wasm.sh`; `pnpm --filter @vbie/editor test`, `exec tsc --noEmit`, `lint` → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): add shape, path and snap queries, setSize and artboard-clipped hits` (+ Co-Authored-By line).

---

### Task 4: SVG import with `usvg`, `vbie import-svg`, WASM and TS `importSvg`

**Files:**
- Create: `core/crates/vbie-editor-core/src/{svg.rs, svg_paint.rs}`, `core/crates/vbie-editor-core/tests/svg.rs`, `core/crates/vbie-editor-core/tests/svg/{basic,gradients,groups,unsupported}.svg` + `.json` goldens
- Modify: `core/crates/vbie-editor-core/{Cargo.toml, src/error.rs, src/lib.rs}`, `core/Cargo.lock`, `core/crates/vbie-editor-wasm/src/lib.rs`, `core/crates/vbie-cli/{Cargo.toml, src/main.rs, tests/cli.rs}`, `AGENTS.md` (layer rules, CLI command line `cargo run -p vbie-cli -- import-svg <in.svg> <out.vbie.json>`), `core/AGENTS.md` (layers 5–6), `editor/src/core/{types.ts, editor-core.ts}`

**Interfaces:**
- Consumes: nested `create` with explicit ids (T1), `Editor::apply`.
- Produces: `svg_commands`, `ImportReport`, `Editor::import_svg`, `EditError::{BadSvg, NoArtboard}`, WASM `import_svg`, TS `EditorCore.importSvg` + `ImportReport` (Contracts; Calls 13, 20, 21).
- `svg_commands` returns exactly one `create` command: the root Group with nested children and explicit ids from `first_id`, depth-first. Props are emitted as JSON numbers rounded to 3 decimals in f64, so the goldens are stable.
- Cargo: `usvg = { version = "=0.50.0", default-features = false }`; then `cargo update -p siphasher --precise 1.0.4` and the Global Constraints age check.
- Fixtures are hand-written in Figma's "Copy as SVG" style:
  - `basic`: a frame-sized `<svg width/height/viewBox>`, a `rect` with `rx`, an `ellipse`, a stroked open `path` with `stroke-linecap="round"`, `fill-opacity`.
  - `gradients`: a `userSpaceOnUse` linearGradient, a radialGradient with `gradientTransform="translate() rotate() scale()"`, `stop-opacity`.
  - `groups`: nested `<g opacity>`, `transform="rotate(…)"`, Figma's `<g clip-path="url(#clip0)">` with a one-rect `<clipPath>`, a `<use>`.
  - `unsupported`: one `mask`, one `filter` drop shadow, one `pattern` fill, one `<text>`, one `<image>`.
- Golden file = pretty JSON `{"commands": [...], "report": {...}}` + `\n`. `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-editor-core --test svg` rewrites it; never edit by hand.
- CLI: `["import-svg", input, output]` → read the text, `Editor::new()`, `import_svg(svg, stem, [0, 0])`, set artboard 1 `name` = stem and `width`/`height` = the report size, write `save_json()`; print `warning: skipped {n} {key}` per skipped key on stderr; usage line added.

- [ ] **Step 1: Write failing tests**
  - `tests/svg.rs` `rect_becomes_a_centered_points_path`: `svg_commands(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect x="10" y="10" width="20" height="10" fill="#ff0000"/></svg>"#, "Test", 2, 1, [0., 0.])` → commands as JSON equal `[{"op":"create","object":{"type":"Group","id":2,"parentId":1,"props":{"name":"Test"},"children":[{"type":"Shape","id":3,"props":{"name":"Vector","x":20.0,"y":15.0},"children":[{"type":"PointsPath","id":4,"props":{"closed":true},"children":[{"type":"Vertex","id":5,"props":{"x":-10.0,"y":-5.0}},{"type":"Vertex","id":6,"props":{"x":10.0,"y":-5.0}},{"type":"Vertex","id":7,"props":{"x":10.0,"y":5.0}},{"type":"Vertex","id":8,"props":{"x":-10.0,"y":5.0}}]},{"type":"Fill","id":9,"children":[{"type":"SolidColor","id":10,"props":{"color":"#FFFF0000"}}]}]}]}}]`; report `{"width":100.0,"height":50.0,"paths":1,"skipped":{}}`.
  - `svg_import_matches_goldens`: for each fixture, `svg_commands(text, stem, 2, 1, [0, 0])` equals `<stem>.json`, and `Editor::new().apply(&commands)` is `Ok` (validates). Also assert that `unsupported`'s report has `skipped == {"filter":1,"image":1,"mask":1,"pattern":1,"text":1}`, and that `groups` contains a ClipPath whose `sourceId` is the id of a Shape named `Clip`.
  - `import_is_one_undo_step_and_offsets_the_group`: `Editor::new().import_svg(rect svg, "Test", [5., 6.])` → `Ok((2, report))`; Group 2 `x 5, y 6`; one `undo()` → document equals `Editor::new()`'s.
  - `odd_svgs_import_or_fail_cleanly` (Review Focus 3), on `Editor::new()`:
    - `"<svg"` → `badSvg`.
    - `<svg xmlns=… width="10" height="10"/>` → Ok; the Group has no children; `paths 0`.
    - text only → `skipped {"text":1}`.
    - `<path d="M0 0" fill="red"/>` → Ok, `paths 0`.
    - `<g transform="scale(0)"><rect …/></g>` → Ok.
    - `viewBox="0 0 1 1" width="100000" height="100000"` with a rect → Ok, finite coordinates.
    - Each Ok leaves a document that `vbie_format::validate` accepts.
    - A document without an artboard (open `{"format":"vbie","version":{"major":1,"minor":0},"minRuntime":{"major":1,"minor":0},"objects":[]}`) → `noArtboard`.
  - `vbie-editor-wasm` `import_svg_reports`: `import_svg_json(rect svg, "Test", 0., 0.)` → `{"id":2,"report":{"width":100.0,"height":50.0,"paths":1,"skipped":{}}}` (follow the crate's private `*_json` pattern).
  - `vbie-cli/tests/cli.rs`:
    - `import_svg_writes_a_valid_document`: `vbie import-svg tests/svg/basic.svg <tmp>.vbie.json` → success, empty stdout. `vbie validate <tmp>` → ok. The artboard is named `basic` and sized to the SVG.
    - `import_svg_warns_on_skipped`: `unsupported.svg` → stderr contains `warning: skipped 1 mask`.
- [ ] **Step 2:** `cargo test --workspace` → FAIL.
- [ ] **Step 3: Implement** per the Interfaces and Call 13. Split `svg.rs` (structure, paths) from `svg_paint.rs` (fills, strokes, gradients, dash) to stay under ~400 lines each.
- [ ] **Step 4: Verify**
  - `cargo test --workspace`, clippy, fmt, coverage → PASS.
  - `cargo tree -i vbie-editor-core --workspace -e normal` → only `vbie-editor-core`, `vbie-editor-wasm`, `vbie-cli`; `cargo tree -p vbie-editor-core -e features -i usvg` shows no `text`/`system-fonts`/`svgz` features.
  - `scripts/build-editor-wasm.sh` succeeds (usvg builds for wasm32).
  - `pnpm --filter @vbie/editor test`, `exec tsc --noEmit` → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): import SVG with usvg in the core, the CLI and the web bridge` (+ Co-Authored-By line).

---

### Task 5: Shape tools — rectangle, ellipse, polygon, star

**Files:**
- Create: `editor/src/tools/shape.ts`, `editor/test/{shape.test.ts, toolbar.test.tsx}`
- Modify: `editor/src/{store/ui.ts, app/shortcuts.ts, app/Toolbar.tsx, app/App.tsx, app/theme.css}`, `editor/test/shortcuts.test.ts`

**Interfaces:**
- Consumes: `Command` `addShape`, `EditorCore.{apply, begin, commit, rollback, artboard}` (T3); `Tool`, `PointerIn`, camera helpers (P2a).
- Produces `shape.ts`:
  - `export function dragRect(from: Pt2, to: Pt2, o: { square: boolean; fromCenter: boolean }): Rect` (artboard space; normalized `w, h ≥ 0`). `square` gives both sides `max(|dx|, |dy|)`, keeping each sign. `fromCenter` treats `from` as the center, so the size doubles.
  - `export class ShapeTool implements Tool { constructor(core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'artboard'>, ui: Store<UiState>, kind: ShapeKind) }`:
    - Drag (≥ 3 screen px): P2a Call 13 pattern with `[{op: 'addShape', parentId: artboard.id, kind, rect: dragRect(from, to, {square: shift, fromCenter: alt})}]`.
    - `up` commits and sets `{selection: [created id], tool: 'select'}`.
    - Click without drag: one `apply` with rect `[x, y, 100, 100]` at the pointer (top-left), then the same selection and tool.
    - Esc (`key`) and `cancel` roll back. No artboard → nothing.
    - Cursor `crosshair`.
- `ToolName` becomes the Contracts union. `shortcut`: `r` → `toolRect`, `o` → `toolEllipse` (plain only; `mod+o` stays `open`).
- Toolbar: buttons Move (V), Rectangle (R), Ellipse (O), a `<select aria-label="Polygon or star">` with options Polygon and Star (`onChange` sets the tool; shows the current one, else Polygon), Hand (H). App maps `rect`/`ellipse`/`polygon`/`star` to memoized `ShapeTool`s.

- [ ] **Step 1: Write failing tests**
  - `shape.test.ts` (fake core recording calls like `select.test.ts`; `artboard()` → `{id: 1, …}`, `apply` → `[7]`; camera `{x: 0, y: 0, zoom: 2}`):
    - `drag_rect_squares_and_centers`: `dragRect([10,10],[110,60],{square: true, fromCenter: false})` → `[10,10,100,100]`; `([10,10],[-90,60], square)` → `[-90,10,100,100]`; `([50,50],[80,60], fromCenter)` → `[20,40,60,20]`; both → `[20,20,60,60]`; `([10,10],[0,5], neither)` → `[0,5,10,5]`.
    - `drag_creates_in_one_transaction`: down (20,20), move (60,40), move (220,120), up → calls `begin, apply([{op: 'addShape', parentId: 1, kind: 'rect', rect: [10,10,20,10]}]), rollback, begin, apply(rect [10,10,100,50]), commit`; selection `[7]`; tool `'select'`.
    - `click_creates_a_100_square`: down/up at (20,20) → one `apply` with rect `[10,10,100,100]`, no `begin`; selection `[7]`, tool `'select'`.
    - `escape_cancels_the_drag`: drag, `key(Escape)` → `rollback`, no `commit`, tool unchanged.
  - `toolbar.test.tsx` (jsdom): choosing `Star` in the select → `ui.get().tool === 'star'`; clicking `Rectangle (R)` → `'rect'`.
  - `shortcuts.test.ts`: add rows `r` → `toolRect`, `o` → `toolEllipse`, `O` with mod → `open`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/editor test`, `exec tsc --noEmit`, `lint`, `build` → PASS. In-app browser: R-drag, O-drag with ⇧ and ⌥, polygon/star from the dropdown, click-to-create; each lands selected under Move and undoes in one ⌘Z.
- [ ] **Step 5: Commit** `feat(editor): add rectangle, ellipse, polygon and star tools` (+ Co-Authored-By line).

---

### Task 6: Pen tool

**Files:**
- Create: `editor/src/tools/pen.ts`, `editor/test/pen.test.ts`
- Modify: `editor/src/{tools/tool.ts, viewport/overlay.ts, viewport/Viewport.tsx, app/shortcuts.ts, app/Toolbar.tsx, app/App.tsx}`, `editor/test/shortcuts.test.ts`

**Interfaces:**
- Consumes: `addPath` (T1/T3), `EditorCore.{apply, begin, commit, rollback, artboard}`.
- Produces: `Tool.finish?()` (Contracts).
- Produces `pen.ts`: `export class PenTool implements Tool { constructor(core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'artboard'>, ui: Store<UiState>); finish(): void }`, per Call 15:
  - Vertices are kept in artboard space. A clicked vertex is sent as `{x, y}`. A dragged vertex is sent with all four handle keys.
  - Preview is applied only with ≥ 2 vertices.
  - `finish()` with ≥ 2 vertices commits and sets `{selection: [id], tool: 'select'}`. With fewer it rolls back any open transaction and sets `tool: 'select'`.
  - `key`: Enter/Escape → `finish()`, true while a session exists.
  - `cancel()` ends only the current drag; the session goes on.
  - `overlay`: vertices as 6 px white squares with a 1 px accent border, the first one filled accent while hovered within 6 px; the last vertex's handles as accent lines with 5 px dots; a 1 px accent rubber band from the last vertex to the hover point.
  - Cursor `crosshair`.
- Viewport calls `finish?.()` on the tool in use: before running any action that is not camera-only, when `ui.tool` changes (on the previous tool) and on cleanup.
- `shortcut`: `p` → `toolPen`. Toolbar gains Pen (P).

- [ ] **Step 1: Write failing tests** (`pen.test.ts`, fake core as in T5, camera zoom 1 at 0, 0; `click(x, y)` = down + up)
  - `click_click_enter_makes_an_open_path`: click (10,10), click (110,10) → calls `begin, apply([{op: 'addPath', parentId: 1, vertices: [{x: 10, y: 10}, {x: 110, y: 10}], closed: false}])`; `key(Enter)` → `commit`; selection `[7]`, tool `'select'`.
  - `drag_adds_mirrored_handles`: click (10,10); down (110,10), move (130,30) with `down: true`, up → last apply `vertices [{x: 10, y: 10}, {x: 110, y: 10, inX: -20, inY: -20, outX: 20, outY: 20}]`.
  - `click_on_the_first_vertex_closes`: clicks (10,10), (110,10), (110,60), then (12,11) → last apply has `closed: true` with 3 vertices, then `commit`.
  - `escape_with_one_vertex_creates_nothing` (Review Focus 4): click (10,10), `key(Escape)` → no `begin`/`commit`/`apply`; tool `'select'`.
  - `finish_commits_an_open_session` (Review Focus 4): two clicks, `finish()` → `commit`; a second `finish()` → nothing more.
  - `shortcuts.test.ts`: `p` → `toolPen`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser: P, clicks and drags draw a live stroked path; clicking the first point closes; Enter/Esc finish; ⌘Z mid-path finishes then removes the whole path; switching tools mid-path keeps it (Review Focus 4).
- [ ] **Step 5: Commit** `feat(editor): add the pen tool` (+ Co-Authored-By line).

---

### Task 7: Path edit mode, select tool refinements, DPR tracking

**Files:**
- Create: `editor/src/{tools/vertex.ts, viewport/dpr.ts}`, `editor/test/{vertex.test.ts, dpr.test.ts}`
- Modify: `editor/src/{tools/select.ts, tools/handles.ts, tools/tool.ts, store/ui.ts, app/selection.ts, app/App.tsx, viewport/Viewport.tsx}`, `editor/test/{select.test.ts, handles.test.ts}`

**Interfaces:**
- Consumes: `EditorCore.{path, apply, begin, commit, rollback, hitTest}` (T3).
- Produces: `ui.editing`, `Tool.dblclick?()`, `invert`, `mapPoint` (Contracts).
- Produces `vertex.ts`: `export class VertexTool implements Tool { constructor(core: Pick<EditorCore, 'path' | 'apply' | 'begin' | 'commit' | 'rollback'>, ui: Store<UiState>) }`, editing `ui.editing` per Call 16:
  - Points are `mapPoint(world, …)` of anchors and of `anchor + handle`. Picking is within 6 screen px, handles before anchors.
  - Dragging an anchor sets the vertex `x`/`y` to `start + invert(world)`-linear · artboard delta.
  - Dragging an `out` handle sets `outX/outY` to the local pointer − anchor, plus `inX/inY` = −that unless `alt`; `in` handles likewise.
  - Drags follow the P2a Call 13 pattern.
  - Click on an anchor selects it (tool-local). ⌫/Delete deletes the selected vertex via one `apply` of `delete`, or deletes the Shape and sets `{editing: null, selection: []}` when the path has 2 vertices.
  - Enter/Escape → `editing: null`. A press that picks nothing → `editing: null`.
  - `overlay`: anchors as 6 px white squares (selected filled accent), handles as accent lines with 5 px dots.
- `SelectTool` (Call 17):
  - Narrow click: `up` after an unstarted move-gesture inside the box, without shift/mod and with > 1 selected, hit-tests the down point; a top-level hit in the selection becomes the whole selection.
  - Axis lock: shift on a move zeroes the smaller of |dx|, |dy|.
  - `dblclick(p)`: hit chain; if a selected id is at chain index k > 0 → select `chain[k − 1]`; else if the selection is `[chain[0]]` and `core.path(chain[0]).paths.length > 0` → `ui.set({editing: chain[0]})`.
  - Its `core` Pick adds `'path'`.
- App routes to the `VertexTool` when `tool === 'select' && editing !== null`. `pruneSelection` also sets `editing: null` when that id is gone.
- Viewport:
  - `dblclick` → `tool.dblclick?.(pointer(e))`.
  - Keydown offers the key to `(active ?? tool).key` first, then runs the shortcut.
  - It subscribes to `watchDpr` and re-runs its resize logic on change.
- `dpr.ts`: `export function watchDpr(onChange: () => void, win: Pick<Window, 'devicePixelRatio' | 'matchMedia'> = window): () => void`. It listens for `change` on `matchMedia(`(resolution: ${dpr}dppx)`)`; on change it calls `onChange` and re-registers for the new ratio. It returns a disposer.

- [ ] **Step 1: Write failing tests**
  - `handles.test.ts` `invert_and_map`: `invert([2,0,0,4,10,20])` → `[0.5,0,0,0.25,-5,-5]`; `invert([0,0,0,1,0,0])` → `null`; `mapPoint([0,1,-1,0,5,0], [1,2])` → `[3,1]`.
  - `vertex.test.ts` (fake `path` → `{world: [2,0,0,2,100,100], paths: [{id: 3, closed: false, vertices: [{id: 4, x: 0, y: 0, inX: 0, inY: 0, outX: 0, outY: 0, cubic: false}, {id: 5, x: 10, y: 0, inX: -5, inY: 0, outX: 5, outY: 0, cubic: true}, {id: 6, x: 20, y: 10, …0, cubic: false}]}]}`, camera zoom 1, `editing 2`):
    - `drag_anchor_moves_the_vertex`: down (100,100), move (110,104), up → `begin, apply([{op: 'set', id: 4, key: 'x', value: 5}, {op: 'set', id: 4, key: 'y', value: 2}]), commit`.
    - `drag_handle_mirrors_unless_alt`: down on out handle of 5 at (130,100), move (130,110) → apply sets `outX 5, outY 5, inX -5, inY -5` on 5; with `alt` → only `outX`, `outY`.
    - `delete_removes_the_selected_vertex`: click (140,120) (vertex 6), `key(Backspace)` → `apply([{op: 'delete', id: 6}])` and returns true.
    - `delete_on_a_two_vertex_path_deletes_the_shape`: path with 2 vertices → `apply([{op: 'delete', id: 2}])`, `editing null`, selection `[]`.
    - `escape_and_empty_click_leave`: `key(Escape)` → `editing null`; on a fresh setup a click at (0,0) → `editing null`.
  - `select.test.ts`:
    - `click_inside_a_multi_selection_narrows`: selection `[2, 8]`, box B0, hit `[8]`, click at (200, 80) (inside the box at zoom 2) → `[8]`.
    - `shift_drag_locks_to_one_axis`: drag (10,10) → (30,14) with shift → matrix `[1,0,0,1,10,0]` (zoom 2).
    - `double_click_goes_one_level_deeper_or_edits_the_path`: selection `[2]`, hit `[4, 3, 2]` → dblclick → `[3]`; selection `[4]`, hit `[4, 3, 2]`, fake `path(4)` with one path → `editing 4`.
  - `dpr.test.ts` `dpr_change_rewatches`: fake `win` with `devicePixelRatio 1` and a `matchMedia` recording queries and listeners; dispose-free run → query `(resolution: 1dppx)`; set ratio 2 and fire its `change` → `onChange` called once, new query `(resolution: 2dppx)`; the disposer removes the current listener.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser:
  - Pen-draw a curve, double-click it, then drag anchors and handles (with and without ⌥) and ⌫ a vertex.
  - Double-click into the groups fixture's Outer → Inner.
  - Narrow click, ⇧-drag axis lock.
  - Move the window to a display with another pixel ratio (or zoom the browser) → the canvas stays sharp.
- [ ] **Step 5: Commit** `feat(editor): add path edit mode and select tool refinements` (+ Co-Authored-By line).

---

### Task 8: Snapping to the pixel grid and to objects

**Files:**
- Create: `editor/src/tools/snap.ts`, `editor/test/snap.test.ts`
- Modify: `editor/src/{tools/select.ts, tools/shape.ts, viewport/overlay.ts}`, `editor/test/{select.test.ts, shape.test.ts}`

**Interfaces:**
- Consumes: `EditorCore.snapTargets` (T3); `SelectTool`, `ShapeTool` (P2a, T5, T7).
- Produces `snap.ts` (artboard space, Call 14):
  ```ts
  export interface Guide { axis: 'x' | 'y'; at: number; from: number; to: number }   // axis 'x' = vertical line at x = at, from/to along y
  export interface Snap { dx: number; dy: number; guides: Guide[] }
  export function snapBox(box: Rect, targets: Rect[], threshold: number): Snap;
  export function snapPoint(p: Pt2, targets: Rect[], threshold: number): { p: Pt2; guides: Guide[] };
  ```
  - A guide spans `min`/`max` of the snapped box (or point) and the target along the other axis.
  - Overlay: `drawGuides(ctx, guides, camera)` draws 1 px `#f24822` lines in screen space.
- SelectTool:
  - Move: at drag start it reads `targets = snapTargets(selection)` and `start = bounds(selection).aabb` once. Each move snaps `start` shifted by the (axis-locked) delta, unless `p.mod` or `bounds` returned `null`.
  - Resize: when the gesture's box is axis-aligned (`corners[0][1] === corners[1][1]` and `corners[0][0] === corners[3][0]`), `to` goes through `snapPoint` (unless `p.mod`).
  - Guides are kept for `overlay` and cleared on up/cancel.
- ShapeTool: `from` (at down) and `to` go through `snapPoint` with `snapTargets([])`, unless `p.mod`. Its core Pick adds `'snapTargets'`.

- [ ] **Step 1: Write failing tests**
  - `snap.test.ts` (numbers within 1e-9 via `toBeCloseTo`):
    - `snaps_edges_to_object_edges`: `snapBox([147.3, 20.2, 30, 30], [[0,0,400,400],[100,100,50,50]], 4)` → `dx ≈ 2.7`, `dy ≈ -0.2`, guides `[{axis: 'x', at: 150, from: 20, to: 150}]`.
    - `pixel_grid_without_targets`: `snapBox([10.4, 10.6, 5, 5], [], 4)` → `dx ≈ -0.4`, `dy ≈ 0.4`, guides `[]`.
    - `centers_snap`: `snapBox([180, 50, 41, 10], [[0,0,400,400]], 4)` → `dx ≈ -0.5` (box center 200.5 → 200), guide `{axis: 'x', at: 200, from: 0, to: 400}`.
    - `nearest_wins_and_ties_take_the_earlier_target`: `snapBox([97, 0, 1, 1], [[0,0,100,100],[0,0,99,100]], 4).dx` → `1` (x1 98 → 99 beats → 100); `snapBox([10, 0, 2, 2], [[0,0,9,100],[0,0,13,100]], 4).dx` → `-1` (x0 → 9 and x1 → 13 tie; the earlier target wins).
    - `snap_point`: `snapPoint([99, 203.5], [[0,0,400,400]], 4)` → `p [99, 200]`, guides `[{axis: 'y', at: 200, from: 0, to: 400}]`.
  - `select.test.ts` (the shared fake gains `snapTargets: () => fake.targets`, default `[]`; existing tests stay green) `move_snaps_and_mod_disables`: zoom 1, camera at 0, 0, targets `[[0,0,400,400]]`, box B0; drag from (60,20) to (64.4,20) → last matrix `[1,0,0,1,4,0]` (box x0 54.4 rounds to 54); the same drag with `mod` → `[1,0,0,1,4.4,0]`.
  - `shape.test.ts` `creation_snaps_to_pixels`: zoom 2, targets `[]`, down (21,21) (from `[10.5,10.5]` → `[11,11]`), move to (221,121) (`[110.5,60.5]` → `[111,61]`) → rect `[11, 11, 100, 50]`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser: drag a shape near another and the artboard center; red guides appear and the shape snaps; ⌘ disables; positions land on whole pixels.
- [ ] **Step 5: Commit** `feat(editor): snap moves, resizes and new shapes to pixels and objects` (+ Co-Authored-By line).

---

### Task 9: Layer tree editing and structural shortcuts

**Files:**
- Create: `editor/src/panels/layers.ts`, `editor/test/layers-model.test.ts`
- Modify: `editor/src/{panels/LayersPanel.tsx, app/App.tsx, app/selection.ts, app/shortcuts.ts, app/theme.css}`, `editor/test/{layers.test.tsx, shortcuts.test.ts}`

**Interfaces:**
- Consumes: `place`, `group`, `ungroup`, `duplicate`, `delete`, `set name` commands; `TreeNode` (P2a).
- Produces `layers.ts`:
  ```ts
  export type Zone = 'above' | 'below' | 'into';
  export function rows(tree: TreeNode | null, collapsed: ReadonlySet<number>): { node: TreeNode; depth: number }[];  // top first; children of collapsed ids hidden
  export function zoneAt(offsetY: number, height: number, container: boolean): Zone;   // Call 23
  export function dropTarget(tree: TreeNode, drag: number[], over: number, zone: Zone): { parentId: number; index?: number } | null;
  ```
  - `dropTarget` returns `null` when `over` is dragged or under a dragged id, and for above/below on the root. `into` → `{parentId: over}`.
  - For above/below: `P` = parent of `over`, `S` = P's children (file order) without the dragged ids, `i` = index of `over` in `S`. Above → `{parentId: P, index: i + 1}`; below → `{parentId: P, index: i}`.
- Produces `app/selection.ts`: `export function topmost(tree: TreeNode | null, ids: number[]): number[]` — drops ids that have a selected ancestor, keeps order.
- `LayersPanel` gains `onRename(id: number, name: string): void` and `onPlace(ids: number[], target: { parentId: number; index?: number }): void`. It holds `collapsed` and the drop indicator in local state. Rows are `draggable`; `dragstart` sets `text/plain` to the id. Rename, zones, indicator and chevrons follow Call 23.
- App:
  - `onRename` → `apply([{op: 'set', id, key: 'name', value}])`. `onPlace` → `apply([{op: 'place', ids, ...target}])`.
  - Actions:
    - `group` → `apply([{op: 'group', ids: topmost}])` → selection `[created]`.
    - `ungroup` → selection = the child ids of the selected Groups (from the tree, before the apply) plus the non-Group selected ids.
    - `duplicate` → selection = created.
    - `delete` → one `apply` of `delete` per `topmost` id, selection `[]`.
    - Each is a no-op with an empty selection.
- `shortcut`: `mod+g` group, `mod+shift+g` ungroup, `mod+d` duplicate, plain `Backspace`/`Delete` → `delete`.

- [ ] **Step 1: Write failing tests**
  - `layers-model.test.ts` (tree `Groups(1)` → `[2 'Outer' Group, 8 'Layered' Group → [9 'Red', 13 'Green']]` as in `layers.test.tsx`):
    - `drop_targets`: `dropTarget(tree, [2], 13, 'above')` → `{parentId: 8, index: 2}`; `(…, [2], 13, 'below')` → `{8, index: 1}`; `([2], 9, 'below')` → `{8, index: 0}`; `([13], 9, 'above')` → `{8, index: 1}`; `([8], 9, 'above')` → `null`; `([8], 8, 'into')` → `null`; `([13], 1, 'into')` → `{parentId: 1}`; `([13], 2, 'into')` → `{parentId: 2}`; `([13], 1, 'above')` → `null`.
    - `zones`: `zoneAt(4, 20, true)` → above, `(10, 20, true)` → into, `(16, 20, true)` → below, `(9, 20, false)` → above, `(11, 20, false)` → below.
    - `rows_hide_collapsed_children`: `rows(tree, new Set([8]))` names → `[Groups, Layered, Outer]`.
    - `topmost_drops_nested_ids`: `topmost(tree, [9, 8, 2])` → `[8, 2]`.
  - `layers.test.tsx` (existing four tests keep passing with the new props):
    - `double_click_renames`: dblclick `Outer` → an input with value `Outer`; type `Box` + Enter → `onRename(2, 'Box')`. Again with Escape → no call. With an empty value + Enter → no call.
    - `drop_places_the_dragged_row`: mock `getBoundingClientRect` → `{top: 0, height: 20}`; `dragStart` on `Red`, `dragOver` + `drop` on `Green` at `clientY 4` → `onPlace([9], {parentId: 8, index: 1})`.
    - `dragging_a_selected_row_moves_the_selection`: selection `[9, 13]`, drag `Red` into `Outer` (`clientY 10`) → `onPlace([9, 13], {parentId: 2})`.
    - `chevron_collapses`: click the chevron of `Layered` → rows `[Groups, Layered, Outer]`.
  - `shortcuts.test.ts` rows: `g` mod → group, `G` mod+shift → ungroup, `d` mod → duplicate, `Backspace` → delete, `Delete` → delete, `Backspace` with mod → `null`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser with `fixtures/groups.vbie.json`:
  - Rename a layer; drag Red above Green, into Outer, and out to the root (a drop indicator shows each time; positions are kept on canvas).
  - ⌘G and ⇧⌘G; ⌘D; ⌫; collapse and expand. Each is one ⌘Z.
- [ ] **Step 5: Commit** `feat(editor): edit the layer tree with rename, drag, group, duplicate and delete` (+ Co-Authored-By line).

---

### Task 10: Design panel — numeric fields with scrub, transform, opacity, blend, corner radius

**Files:**
- Create: `editor/src/panels/{live.ts, NumberField.tsx}`, `editor/test/{live.test.ts, number-field.test.tsx, design-panel.test.tsx}`
- Modify: `editor/src/{panels/design.ts, panels/DesignPanel.tsx, tools/handles.ts, app/App.tsx, app/theme.css}`, `editor/test/design.test.ts`

**Interfaces:**
- Consumes: `transform`, `setSize`, `set` commands; `EditorCore.{bounds, props, shape, apply, begin, commit, rollback}` (T3).
- Produces: `LiveEdit`, `Phase`, `rotateAbout` (Contracts).
- Produces `NumberField.tsx`: `NumberField({ label, value, onChange, onCancel, step = 1, min, max, suffix }: { label: string; value: number | null; onChange(v: number, phase: Phase): void; onCancel(): void; step?: number; min?: number; max?: number; suffix?: string })`.
  - Display: `null` shows the placeholder `Mixed`; a number shows `fmt` (P2a design.ts) + `suffix`.
  - Typing: Enter or blur parses with `parseFloat` (suffix ignored), clamps and calls `onChange(v, 'commit')`. Invalid or empty text reverts with no call. Esc reverts and blurs.
  - Label scrub: pointer-down on the label captures the pointer. Each move calls `onChange(clamp(start + (clientX − x0)·step·(shift ? 10 : 1)), 'preview')`. Up after a move calls `onChange(last, 'commit')`; up without a move calls nothing. `pointercancel`/`lostpointercapture` mid-scrub → `onCancel()`. The label cursor is `ew-resize`.
- Produces `design.ts` additions: `positionMatrix(b: Bounds, axis: 'x' | 'y', v: number): Matrix` (translate by `v − corner0[axis]`) and `rotationMatrix(b: Bounds, deg: number): Matrix` (`rotateAbout(obb center, −deg·π/180 − obb.rotation)`, P2a Call 24 sign).
- `DesignPanel({ core, selection, revision })` (it queries inside; `revision` re-queries) has these rows, per Call 18:
  - X, Y, W, H, ⟳.
  - Opacity % (`min 0, max 100`; `set opacity v/100` per id).
  - Blend `<select>`, with the 12 `BlendMode` names, when `props` has `blendMode`.
  - Corner radius, `min 0`, when the single selected Shape has exactly one geometry of type Rect/Polygon/Star; it targets that geometry id.
  - Every field change goes through one `LiveEdit` with a builder that reads `bounds`/`props` at call time; `onCancel` → `live.cancel()`.

- [ ] **Step 1: Write failing tests**
  - `live.test.ts` (fake core recording calls; `build` pushes `'build'`):
    - `preview_rolls_back_then_rebuilds`: `change(build, 'preview')` twice then `change(build, 'commit')` → `begin, build, apply, rollback, begin, build, apply, rollback, begin, build, apply, commit`.
    - `commit_without_preview_is_one_apply`: → `build, apply`.
    - `cancel_rolls_back_only_when_open`: `cancel()` alone → nothing; after a preview → `rollback`, and `open` is false.
  - `number-field.test.tsx` (jsdom):
    - `enter_and_blur_commit`: type `42` + Enter → `onChange(42, 'commit')`; type `7` + blur → `onChange(7, 'commit')`.
    - `invalid_text_reverts_without_commit` (Review Focus 5): `abc` + Enter → no call, input shows the old value; empty + Enter → no call.
    - `mixed_shows_placeholder`: `value null` → placeholder `Mixed`.
    - `scrub_previews_then_commits`: value 10, `pointerDown` on the label at clientX 100, `pointerMove` 110 → `(20, 'preview')`, with `shiftKey` 103 → `(40, 'preview')`, `pointerUp` → `(40, 'commit')`; `min 0` clamps a move to 0 at clientX 50.
    - `scrub_cancel_rolls_back` (Review Focus 5): pointer-down, move, `pointerCancel` → `onCancel` called once, no commit.
  - `design.test.ts`: `positionMatrix(B0, 'x', 60)` → `[1,0,0,1,10,0]`; `positionMatrix(B0, 'y', 5)` → `[1,0,0,1,0,-10]`; `rotationMatrix(B0, 90)` → `[0,-1,1,0,60,140]` (1e-9); `rotateAbout([0,0], Math.PI/2)` → `[0,1,-1,0,0,0]`.
  - `design-panel.test.tsx` (fake core: `bounds` → B0, `props` → `{opacity: {value: 1, mixed: false, animated: false}, blendMode: {value: 'normal', …}}`, `shape` → `{geometry: [{id: 3, type: 'Rect'}], …}`, `props([3])` → `{cornerRadius: {value: 0, …}}`), selection `[2]`:
    - `typing_x_applies_a_transform`: X `60` + Enter → `apply([{op: 'transform', ids: [2], matrix: [1,0,0,1,10,0]}])`.
    - `typing_w_sets_size`: W `120` + Enter → `apply([{op: 'setSize', ids: [2], width: 120}])`.
    - `opacity_and_radius_and_blend`: opacity `50` + Enter → `set opacity 0.5` on 2; radius `8` + Enter → `set cornerRadius 8` on 3; blend `multiply` → `set blendMode 'multiply'` on 2.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser: type and scrub X/Y/W/H/⟳, opacity, radius and blend on a rect, a group and a multi-selection; each edit is one ⌘Z; Esc during a scrub restores.
- [ ] **Step 5: Commit** `feat(editor): edit transform, opacity, blend and corner radius in the design panel` (+ Co-Authored-By line).

---

### Task 11: Fill and stroke sections — solid color, gradients and stops, stroke properties

**Files:**
- Create: `editor/src/panels/{paint.ts, ColorField.tsx, PaintSection.tsx}`, `editor/test/{paint.test.ts, paint-section.test.tsx}`
- Modify: `editor/src/{panels/DesignPanel.tsx, app/theme.css}`

**Interfaces:**
- Consumes: `EditorCore.shape` + `ShapeInfo` (T3); `LiveEdit`, `NumberField` (T10); nested `create` (T1).
- Produces `paint.ts`:
  ```ts
  export function hexOf(argb: string): string;                  // '#FF3B5BDB' → '#3b5bdb'
  export function alphaOf(argb: string): number;                // '#803B5BDB' → 50 (percent, rounded)
  export function toArgb(hex: string, alphaPct: number): string; // ('#3b5bdb', 50) → '#803B5BDB' (alpha = round(pct·2.55), uppercase)
  export function parseHex(text: string): string | null;        // '3b5bdb' | '#3B5BDB' → '#3b5bdb'; 'abc' → '#aabbcc'; 'xyz' → null
  export function newFill(shape: number): Command;              // create Fill + SolidColor #FFD9D9D9
  export function newStroke(shape: number): Command;            // create Stroke thickness 1 + SolidColor #FF000000
  export function newTrim(stroke: number): Command;             // create TrimPath (defaults)
  export function newDash(stroke: number): Command;             // create Dash + DashSegment 10, DashSegment 10
  export function swapPaint(owner: number, old: PaintInfo | null, type: PaintInfo['type'], box: ShapeInfo['box']): Command[]; // Call 19
  ```
- `ColorField({ color, onChange, onCancel }: { color: string; onChange(argb: string, phase: Phase): void; onCancel(): void })`:
  - Swatch: `<input type="color" aria-label="Color">`; `input` → preview, `change` → commit.
  - Hex: `<input aria-label="Hex">`; Enter/blur → `parseHex`, then commit or revert.
  - Alpha: `NumberField` (`%`, 0–100).
- `PaintSection({ core, live, info, shapeId })`:
  - Fill block, header `Fill` with `+` (`newFill`). Each fill, top first, gets: a type `<select aria-label="Paint type">` (Solid/Linear/Radial → `swapPaint`), a `ColorField` (`set color` on the SolidColor), or for gradients one row per stop (position % `NumberField` → `set position v/100`, `ColorField`, `−` → `delete stop`) plus `+ stop` (create GradientStop `{position: 0.5, color: last stop's color}`), and `−` (`delete` fill).
  - Stroke block: the same, plus thickness (`min 0`), cap and join selects.
  - DesignPanel shows it when exactly one Shape is selected.

- [ ] **Step 1: Write failing tests**
  - `paint.test.ts`:
    - `color_helpers`: the examples in the signatures above; `toArgb('#000000', 100)` → `'#FF000000'`; `alphaOf('#00FF0000')` → `0`.
    - `new_paint_commands`: `newFill(2)` deep-equals `{op: 'create', object: {type: 'Fill', parentId: 2, children: [{type: 'SolidColor', props: {color: '#FFD9D9D9'}}]}}`; `newDash(7)` → Dash under 7 with children `[{type: 'DashSegment', props: {length: 10}}, {type: 'DashSegment', props: {length: 10}}]`.
    - `swap_paint_uses_box_defaults`: `swapPaint(4, {id: 5, type: 'SolidColor', color: '#FF3B5BDB'}, 'LinearGradient', [-50, -25, 50, 25])` → `[{op: 'delete', id: 5}, {op: 'create', object: {type: 'LinearGradient', parentId: 4, props: {startX: -50, startY: 0, endX: 50, endY: 0}, children: [{type: 'GradientStop', props: {position: 0, color: '#FF3B5BDB'}}, {type: 'GradientStop', props: {position: 1, color: '#003B5BDB'}}]}}]`. The radial version → props `{centerX: 0, centerY: 0, radius: 50}`. Back to solid from a gradient whose first stop is `#FF112233` → `[delete, create SolidColor {color: '#FF112233'}]`. With box `null` → linear `startX -50, endX 50`.
  - `paint-section.test.tsx` (fake core; `info` = bounce's `shape 2` JSON from T3 plus a stroke `{id: 9, thickness: 2, cap: 'butt', join: 'miter', miterLimit: 4, paint: {id: 10, type: 'SolidColor', color: '#FF000000'}, trim: null, dash: null}`):
    - `add_and_remove_fill`: click Fill `+` → `apply([newFill(2)])`; click the fill's `−` → `apply([{op: 'delete', id: 4}])`.
    - `hex_commits_a_color`: Hex `ff0000` + Enter → `apply([{op: 'set', id: 5, key: 'color', value: '#FFFF0000'}])`; `zz` + Enter → no apply.
    - `paint_type_swaps_in_one_apply`: select `Linear` → one `apply` equal to `swapPaint(4, …, 'LinearGradient', [-50,-25,50,25])`.
    - `stroke_fields`: thickness `3` + Enter → `set thickness 3` on 9; cap `round` → `set cap 'round'` on 9.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `test`, `tsc --noEmit`, `lint`, `build` → PASS. In-app browser with `fixtures/paint.vbie.json`:
  - Add/remove fills and strokes; pick colors (the swatch drag previews live, and is one undo); set alpha.
  - Switch solid ↔ linear ↔ radial; edit, add and remove stops; change thickness, cap and join. The canvas matches each time.
- [ ] **Step 5: Commit** `feat(editor): edit fills, strokes and gradients in the design panel` (+ Co-Authored-By line).

---

### Task 12: Effects section, clipboard, SVG import UI and toast

**Files:**
- Create: `editor/src/{panels/EffectsSection.tsx, io/clipboard.ts, app/Toast.tsx}`, `editor/test/{effects-section.test.tsx, clipboard.test.ts}`
- Modify: `editor/src/{panels/DesignPanel.tsx, io/files.ts, app/App.tsx, app/Toolbar.tsx, app/shortcuts.ts, store/ui.ts, viewport/Viewport.tsx, app/theme.css}`, `editor/test/{files.test.ts, shortcuts.test.ts}`

**Interfaces:**
- Consumes: `newTrim`, `newDash` (T11); `NumberField`, `LiveEdit` (T10); `EditorCore.{copy, importSvg}` (T3–T4); `paste` (T2).
- Produces: `ui.toast` (Contracts).
- `EffectsSection({ core, live, info })` acts on the first stroke (Call 19); it is hidden without a stroke.
  - `Trim path` header `+` (`newTrim`) / `−` (`delete`). Fields: Start %, End %, Offset % (`set start|end|offset v/100`) and a mode select.
  - `Dash` header `+` (`newDash`) / `−`. Fields: Dash (segment 0 `length`), Gap (segment 1 `length`, shown only when present), Offset (`set offset`), each `min 0` except offset.
- Produces `io/clipboard.ts`:
  ```ts
  export function clipText(clip: Clip): string;                     // JSON.stringify
  export function readClip(text: string): { kind: 'nodes'; objects: NewObject[] } | { kind: 'svg'; svg: string } | null;  // Call 22
  export function importMessage(r: ImportReport): string;           // 'Imported 3 paths' | 'Imported 1 path; skipped 1 mask, 2 filters'
  ```
  `importMessage` lists skipped keys in the report's key order, plural = key + `s` when n ≠ 1.
- `io/files.ts`: `openFile(env = browserEnv, kind: 'vbie' | 'svg' = 'vbie')`. `pickFile(accept: string)` receives `'.vbie,.json'` or `'.svg'`. The picker gets `types: [{ description: 'SVG', accept: { 'image/svg+xml': ['.svg'] } }]` for svg.
- `Toast({ ui })` renders `ui.toast` (non-empty) bottom-center over the canvas. The App helper `toast(text)` sets it and clears it after 4 s (a newer toast restarts the timer).
- App:
  - Window `copy`/`paste` listeners (skip editable targets). Copy: with a selection, `clipboardData.setData('text/plain', clipText(core.copy(topmost)))` + `preventDefault`. Paste: `readClip(getData('text/plain'))`, then:
    - nodes → `apply([{op: 'paste', parentId: artboard.id, objects}])`, selection = created;
    - svg → `importSvg(svg, 'SVG')`, selection `[id]`, `toast(importMessage(report))`.
  - `importSvg` action and the toolbar `Import SVG` button: `openFile(undefined, 'svg')` → `TextDecoder` → `importSvg(text, name without .svg)`.
  - Viewport `onDropFiles(files, at)` prop: `dragover` with files → `preventDefault`; `drop` → `.svg` names or `image/svg+xml` types are imported at the artboard drop point.
  - An `EditorError` from import → `toast(e.message)`.
- `shortcut`: `mod+shift+k` → `importSvg`.

- [ ] **Step 1: Write failing tests**
  - `clipboard.test.ts`:
    - `read_clip_kinds`: `readClip('  <svg …></svg>')` → svg; `readClip('<?xml version="1.0"?><svg/>')` → svg; `readClip(clipText({vbie: 'nodes', version: 1, objects: [{type: 'Shape', id: 2}]}))` → `{kind: 'nodes', objects: [{type: 'Shape', id: 2}]}`; `readClip('{"vbie":"nodes","version":2,"objects":[]}')`, `readClip('hello')`, `readClip('{')` → `null`.
    - `import_message`: `{width: 1, height: 1, paths: 3, skipped: {}}` → `'Imported 3 paths'`; `{…, paths: 1, skipped: {filter: 2, mask: 1}}` → `'Imported 1 path; skipped 2 filters, 1 mask'`.
  - `files.test.ts` `open_svg_uses_svg_accept`: env without picker → `pickFile` called with `'.svg'`; env with picker → called with `types[0].accept` = `{ 'image/svg+xml': ['.svg'] }`.
  - `effects-section.test.tsx` (info with stroke 9 and no effects, then with `trim {id: 11, start: 0, end: 0.6, offset: 0.5, mode: 'sequential'}` and `dash {id: 12, offset: 0, segments: [{id: 13, length: 20}, {id: 14, length: 10}]}`):
    - `adds_trim_and_dash`: Trim `+` → `apply([newTrim(9)])`; Dash `+` → `apply([newDash(9)])`.
    - `edits_trim_and_dash`: End `30` + Enter → `set end 0.3` on 11; Gap `5` + Enter → `set length 5` on 14; Trim `−` → `delete 11`.
    - `hidden_without_a_stroke`: info with `strokes: []` → no `Trim path` text.
  - `shortcuts.test.ts`: `K` mod+shift → `importSvg`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm -r test`, `pnpm --filter @vbie/editor exec tsc --noEmit`, `lint`, `build` → PASS; `cargo test --workspace` → PASS; goldens untouched. In-app browser, with screenshots into `docs/progress/img/p2b-<step>.png` for the controller:
  - Add and edit trim and dash on a stroked ellipse.
  - ⌘C/⌘V a group: the paste lands in place, as one undo.
  - Paste the text of `core/crates/vbie-editor-core/tests/svg/gradients.svg`: it imports with a toast.
  - Drop `basic.svg` onto the canvas: it lands at the drop point.
  - Import SVG via the button and ⇧⌘K: the toast reads `Imported …; skipped 1 filter, 1 image, 1 mask, 1 pattern, 1 text` for `unsupported.svg`.
  - Save, reopen, and export `.vbie`; it plays in `pnpm --filter web-gallery dev` (drop it into `fixtures/` only for the check, then delete it).
- [ ] **Step 5: Commit** `feat(editor): add effects editing, clipboard and SVG import with an import toast` (+ Co-Authored-By line).
