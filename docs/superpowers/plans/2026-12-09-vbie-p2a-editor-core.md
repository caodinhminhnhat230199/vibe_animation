# vbie P2a — Editor core + shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A designer opens, views, selects, moves, resizes and rotates the objects of a `.vbie` file in a Figma-like web editor, with undo/redo, and saves `.vbie.json` (with an `editor` block) or exports `.vbie`; every edit goes through one serialisable, validated, undoable command API in Rust.

**Architecture:** `vbie-format` and `vbie-runtime` gain small additive APIs (`validate`, value JSON helpers, `File::from_document`, `Instance::seek`, `Instance::nodes`). A new crate `vbie-editor-core` owns the document, commands with exact inverses, transactions, history, preview and geometry queries; `vbie-editor-wasm` exposes it as JSON in / JSON out plus a zero-copy draw list (ADR-0005). The `editor/` app (Vite + React 19 + TS) is a thin shell: a UI store, a camera, a viewport that replays the core's own draw list with `@vbie/web`'s `Replayer`, a select tool that turns pointer drags into `transform` commands, and read-only layers/design panels.

**Tech Stack:** Rust (edition 2024, serde/serde_json/thiserror from the workspace, wasm-bindgen 0.2 as in `vbie-wasm`), wasm-pack, TypeScript 5.9, React `19.3.1`, Vite `7.3.8`, Vitest `3.2.7`, jsdom `31.0.1`, `@testing-library/react` `16.3.3`.

**Spec:** `docs/superpowers/specs/2026-12-09-vbie-p2-design.md` (section "Split", part **P2a — Editor core + shell**; Architecture, Commands, Transactions and history, Queries, Editor UX, Editor app structure, Testing, Constraints). Parent: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` §7–8. Zero-copy rule: `docs/adr/0005-zero-copy-wasm-draw-list.md`. Style reference: `docs/superpowers/plans/2026-12-08-vbie-p1c-runtime-parity.md`.

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml` (1.100.1); Node 24, pnpm 11.5.1. Local shell: run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.
- Workspace lints apply to the new crates (`[lints] workspace = true`): `unsafe_code = "forbid"`, clippy `unwrap_used`/`expect_used` deny (allowed in tests). Errors are `thiserror` enums. No panic path reachable from command/query JSON, file bytes or pointer input.
- Layer rules (added to `AGENTS.md`): `vbie-editor-core` -> `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`; `vbie-editor-wasm` -> `vbie-editor-core`. No other crate depends on an editor crate: `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core` and `vbie-editor-wasm`.
- Coverage: `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90` (the `vbie-editor-core` flag is added in Task 2).
- P1 goldens stay byte-identical: `git status --porcelain fixtures/golden fixtures/golden-img` is empty after every task.
- ≤ ~400 changed lines per task, excluding `pnpm-lock.yaml`, `Cargo.lock` and generated files (`editor/src/wasm/`); split files beyond ~400 lines.
- New dependencies are exact: Cargo `=x.y.z` (none new in P2a; `wasm-bindgen = "0.2"` reuses the line from `vbie-wasm`), package.json `"x.y.z"`. Editor versions: `react` `19.3.1`, `react-dom` `19.3.1`, `@types/react` `19.3.1`, `@types/react-dom` `19.3.0`, `@types/node` `24.19.4`, `vite` `7.3.8`, `vitest` `3.2.7`, `jsdom` `31.0.1`, `@testing-library/react` `16.3.3` (all published ≥ 2 weeks before 2026-12-09; the last five are already in `pnpm-lock.yaml`).
- Editor rules (spec): React holds only UI state and read-only snapshots; tools and panels change the document only through `editor/src/core/`; TS geometry is limited to camera/screen transforms and handle math. No state library, router or UI kit.
- Conventional commits, local only: branch `feat/p2-editor`, never push, never commit `.superpowers/`. Commit with `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`.
- The controller updates `docs/progress/2026-12-09-p2-progress.html` after each task; implementers do not edit it.

## Calls (decisions this plan makes)

1. **`Instance::nodes()` instead of `shapes()`.** It yields every Group, Shape and Image (groups with no geometry), so group bounds and the `transform` command read the runtime's own world matrices. Images yield their centered `w × h` rect, so they can be selected.
2. **`Instance::seek(animation: Option<usize>, time: f32) -> bool`.** `None` = base pose (no animation applied), which is what the editor shows in P2a (Design mode only). It returns `false` for an out-of-range index instead of a new `RuntimeError` variant, so `vbie-ffi`'s exhaustive `code_of` is untouched.
3. **`vbie-format` also exports `value_from_json` / `value_to_json`** (today's private `parse_value` / `push_value`), so command values use exactly the file's JSON value syntax. `validate` additionally checks `MAX_OBJECTS` and float finiteness, because editor documents never pass through a reader.
4. **`File::from_document(&Document) -> File` is infallible**: the builder already skips misses. Commands keep the document acyclic and id-unique between commits.
5. **Ids**: an omitted id is `max id + 1` (1 in an empty document); an explicit id must be unused.
6. **Sibling order**: `index` counts the parent's children in file order (0 = drawn first = bottom). A created or moved object goes into the flat list right before the current child at `index`; an omitted or too-large `index` appends at the end of the list (top). Parentless objects are siblings of each other. The layers panel lists children in reverse (top first, as Figma).
7. **Delete cascade**: the deleted set is the object, its descendants, and every object holding a *required* reference (`objectId`, `sourceId`, `assetId`) to a deleted object, transitively, with their descendants. Optional references to a deleted object (`interp`) are unset first. Objects are removed in descending flat position; the inverse re-inserts in ascending position and restores unset properties at their original index.
8. **`id` and `parentId` are read-only for `set`/`unset`** (reparent with `move`); unsetting a required property is refused. Required properties and reference targets are otherwise checked by `validate` at commit.
9. **Inverses are flat-list records** (`Insert`, `Remove`, `Prop`), so undo restores the `Document` exactly (equal value, byte-identical `write_json`). A `move` records `Insert{from, original}` + `Remove{to}`.
10. **Transactions**: `apply` outside a transaction is its own transaction (one undo step). A failing command reverts the whole `apply` batch, inside or outside a transaction. Commit runs `vbie_format::validate`; on error the transaction rolls back and `invalid` is returned. Undo/redo/begin while a transaction is open → `transactionOpen`. An empty commit adds no step. History keeps 200 steps (oldest dropped).
11. **Coalescing**: inside one transaction, a `Prop` record for an `(id, key)` already recorded is dropped, so undo restores the value from before the transaction.
12. **Compound `transform { ids, matrix }`** (artboard space, `W' = M·W`) is the only P2a compound op; it expands to `set`s of `x`, `y`, `rotation`, `scaleX`, `scaleY` (origin kept). Ids under another selected id are dropped; only Group/Shape/Image are accepted. Decomposition of `L' = P⁻¹·M·P·L` (`P` = parent world from `nodes()`, identity under the artboard; `L` from the object's values): a matrix whose linear part is the identity changes only `x`/`y` (`(x, y) += P⁻¹`'s linear part · `(tx, ty)`), so a move never rewrites rotation or scale with float noise; otherwise rotation `r` = whichever of `atan2(b, a)` and `atan2(−b, −a)`, each shifted by a multiple of 2π, is nearest the old rotation (a tie takes `atan2(b, a)`; old rotation when `a = b = 0`); `scaleX = a·cos r + b·sin r`, `scaleY = −c·sin r + d·cos r` (skew dropped); `(x, y) = L'·(originX, originY)`. Values that are bitwise unchanged are not set. Math in f64, stored as f32.
13. **Drags re-apply from the start**: the select tool calls `begin()` on the first move, then per later move `rollback(); begin(); apply([transform(total matrix since pointer-down)])`, and `commit()` on pointer-up. No accumulated error, and a resize through zero scale recovers. Coalescing (Call 11) still holds for callers that repeat `set`.
14. **Resize scales the node** (`scaleX`/`scaleY`), whatever its type. Ceiling: strokes and corner radii scale with it. P2b's W/H fields may set Rect/Ellipse geometry instead.
15. **Preview**: the document change marks the preview dirty; the next draw/query rebuilds `File::from_document` + a new `Instance` on the first artboard and calls `seek(None, time)` (`// ponytail:` full rebuild per change; incremental rebuild per artboard if drags on large files lag). The editor draws with `Viewport { width: artboard w, height: artboard h, fit: Contain }`, so the fit is identity and the draw list is in artboard units; the canvas applies the camera, then clips to the artboard rect (what a runtime canvas shows).
16. **Bounds** are geometry bounds without stroke, with tight cubic extrema. `obb` is the node's local box (union of its geometry mapped into its own frame) for exactly one id, else the AABB as a box with rotation 0. **Hit test** walks nodes topmost first; a Shape is hit inside its first Fill (by its rule) or within `stroke/2·√|det W| + tolerance` of its outline (cubics flattened to 16 segments — `// ponytail:` fixed subdivision); an Image inside its rect. It returns the ancestor chain `[leaf, …, top-level]` (artboard excluded). **inRect** returns the top-level node ids whose AABB touches the rect.
17. **Tree query** covers the first artboard and only Group/Shape/Image nodes; the panel is fully expanded and read-only in P2a.
18. **Errors cross WASM as `JsError` whose message is `{"code":…,"message":…}`**; the TS bridge throws `EditorError(code, message)`.
19. **Editor block**: open reads the root `"editor"` value (kept only if it is a JSON object); save inserts `"editor": <compact JSON>` before the final `}` of `write_json`'s text; binary export drops it. TS writes `{ "version": 1, "selection": [...], "view": { "x", "y", "zoom" } }` and restores it only when `version === 1`.
20. **`@vbie/web` gains a `./render` subpath export** (`decode`, `DecodeError`, `Command`, `Replayer`, `ReplayHost`, `Ctx2D`, `browserHost`), so the editor replays without importing the runtime WASM bridge.
21. **React 19.3.1 in `editor/` only** (`@vbie/react` and the gallery stay on 18.3.1); JSX via esbuild `jsx: 'automatic'` as in `web-gallery` (no `@vitejs/plugin-react`).
22. **Deferred to P2c**: `command_schema`, `summary`, `animations` queries and `render_frame` (the spec's P2c bullet lists them), so `vbie-editor-core` does not depend on `vbie-raster` yet. ⇧2 (zoom to selection) is included because it only needs `bounds`.
23. **Camera**: `screen = artboard · zoom + (x, y)` in CSS px; zoom in `[0.02, 256]`; wheel pans, ⌘/Ctrl+wheel and pinch (`ctrlKey` wheel) zoom about the cursor by `2^(−clamp(deltaY, −50, 50)/50)` (`deltaMode` 1 → ×16); hit tolerance is 4 screen px (`4 / zoom` artboard units).
24. **Design panel rotation uses Figma's sign**: displayed degrees = `−rotation · 180/π` (Figma's positive is counter-clockwise; our radians are clockwise on screen).

## Contracts (shared by every task)

### Command JSON (`apply` takes a JSON array of these)

```jsonc
{ "op": "create", "object": { "type": "Shape" | 100, "id": 14 /*opt*/, "parentId": 1 /*opt*/, "props": { "name": "Box", "x": 10 } /*opt*/ }, "index": 0 /*opt*/ }
{ "op": "delete", "id": 2 }
{ "op": "set",   "id": 2, "key": "cornerRadius" | 100, "value": 4 }
{ "op": "unset", "id": 2, "key": "name" }
{ "op": "move",  "id": 13, "parentId": 1 /*opt: omitted = parentless*/, "index": 0 /*opt*/ }
{ "op": "transform", "ids": [2, 8], "matrix": [a, b, c, d, tx, ty] }      // Task 6
```

Values use the `.vbie.json` syntax per kind (`value_from_json`): float → number; uint → integer; `property` → property name; id → integer; enum → name string (`"evenodd"`); color → `"#AARRGGBB"`; string; bool; bytes → base64 string. `props` keys are property names; `type`/`key` accept a registry name or number. `object` rejects unknown fields.

Result of `apply`: `{ "created": [14] }` (ids of `create` commands, in order).

### Query JSON

| query | result |
|---|---|
| `{"query":"tree"}` | `TreeNode \| null`, `TreeNode = {"id":1,"type":"Artboard","name":"Main","children":[TreeNode…]}` (file order) |
| `{"query":"artboard"}` | `{"id":1,"name":"Main","width":200,"height":200} \| null` |
| `{"query":"props","ids":[2]}` | `{"<name>": {"value": <json> \| null, "mixed": bool, "animated": bool}, …}` for keys owned by every id's type except `id`/`parentId`; `value` = stored or default value, `null` when mixed or absent without default; `animated` = a KeyedProperty targets that `(id, key)` |
| `{"query":"bounds","ids":[2],"time":0}` | `{"aabb":[x,y,w,h],"obb":{"corners":[[x,y],[x,y],[x,y],[x,y]],"width":w,"height":h,"rotation":r}} \| null` — corners = frame·(minx,miny), (maxx,miny), (maxx,maxy), (minx,maxy) |
| `{"query":"hitTest","x":100,"y":40,"time":0,"tolerance":4}` | `[leaf, …, topLevel] \| null` |
| `{"query":"inRect","rect":[x,y,w,h],"time":0}` | `[ids…]` (top-level, file order; negative w/h normalized) |

`time` and `tolerance` default to 0. Unknown ids in `props`/`bounds` → `unknownId`.

### Errors (`EditError`, `vbie-editor-core/src/error.rs`)

| variant | `code()` | Display |
|---|---|---|
| `BadCommand(String)` | `badCommand` | `bad command: {0}` |
| `BadQuery(String)` | `badQuery` | `bad query: {0}` |
| `UnknownId(u32)` | `unknownId` | `unknown object {0}` |
| `UnknownType(String)` | `unknownType` | `unknown type {0:?}` |
| `UnknownProperty(String)` | `unknownProperty` | `unknown property {0:?}` |
| `NotOwned { type_name: &'static str, key: &'static str }` | `notOwned` | `{type_name} has no property {key:?}` |
| `WrongKind { key: &'static str, expected: &'static str }` | `wrongKind` | `property {key:?} expects a {expected} value` |
| `NonFinite { key: &'static str }` | `nonFinite` | `property {key:?} must be a finite number` |
| `WrongParent { type_name: &'static str, expected: &'static str }` | `wrongParent` | `{type_name} must be a child of {expected}` |
| `NoParentAllowed(&'static str)` | `noParentAllowed` | `{0} takes no parent` |
| `DuplicateId(u32)` | `duplicateId` | `object id {0} already exists` |
| `ReadOnlyKey(&'static str)` | `readOnlyKey` | `property {0:?} cannot be set directly` |
| `RequiredKey(&'static str)` | `requiredKey` | `property {0:?} is required` |
| `Cycle { id: u32 }` | `cycle` | `object {id} cannot move into its own subtree` |
| `NotTransformable(u32)` | `notTransformable` | `object {0} has no transform` |
| `TransactionOpen` | `transactionOpen` | `a transaction is already open` |
| `NoTransaction` | `noTransaction` | `no transaction is open` |
| `Invalid(FormatError)` | `invalid` | `invalid document: {0}` |
| `BadFile(FormatError)` | `badFile` | `cannot open file: {0}` |
| `BadEditorBlock` | `badEditorBlock` | `editor block must be a JSON object` |

`expected` for `WrongKind`: float `number`, uint `integer` (`property` name kind: `property name`), id `object id`, enum `enum name`, color `color`, string `string`, bytes `base64 string`, bool `boolean`. `expected` for `WrongParent` is the registry's `parents_text`. A matrix with a non-finite entry → `NonFinite { key: "matrix" }`. `FormatError::InvalidNumber` from a value maps to `NonFinite`, every other value error to `WrongKind`, `Ok(None)` from a `property` value to `UnknownProperty(<text>)`.

### Rust API

```rust
// vbie-format (Task 1)
pub fn validate(doc: &mut Document) -> Result<LoadReport, FormatError>;
pub fn value_from_json(def: &PropDef, json: &str, id: u32) -> Result<Option<Value>, FormatError>;
pub fn value_to_json(def: &PropDef, value: &Value) -> String;

// vbie-runtime (Task 1)
impl File { pub fn from_document(doc: &Document) -> File; }
impl Instance {
    pub fn seek(&mut self, animation: Option<usize>, time: f32) -> bool; // time clamped to [0, duration], NaN → 0
    pub fn nodes(&self) -> Vec<NodeView<'_>>;                          // draw order (depth-first, file order)
}
pub struct NodeView<'a> {
    pub id: u32,
    pub world: Mat2D,                    // artboard space, fit excluded, finite (non-finite nodes are skipped)
    pub geometry: Option<Cow<'a, Path>>, // Shape: base path (None when empty); Image: Path::rect(w, h); Group: None
    pub fill: Option<FillRule>,          // rule of the Shape's first Fill
    pub stroke: f32,                     // largest positive finite Stroke thickness, else 0
}

// vbie-editor-core (Tasks 2–6)
pub fn parse_commands(json: &str) -> Result<Vec<Command>, EditError>;   // a JSON array
pub fn parse_query(json: &str) -> Result<Query, EditError>;
impl Editor {                         // also `impl Default` (= new)
    pub fn new() -> Editor;           // one Artboard {id 1, name "Artboard", width 400, height 400}
    pub fn open(bytes: &[u8]) -> Result<Editor, EditError>;
    pub fn document(&self) -> &Document;
    pub fn revision(&self) -> u32;    // +1 (wrapping) on every document change
    pub fn apply(&mut self, cmds: &[Command]) -> Result<Vec<u32>, EditError>;
    pub fn begin(&mut self) -> Result<(), EditError>;
    pub fn commit(&mut self) -> Result<(), EditError>;
    pub fn rollback(&mut self) -> Result<(), EditError>;
    pub fn undo(&mut self) -> Result<bool, EditError>;
    pub fn redo(&mut self) -> Result<bool, EditError>;
    pub fn can_undo(&self) -> bool;
    pub fn can_redo(&self) -> bool;
    pub fn query(&mut self, q: &Query) -> Result<serde_json::Value, EditError>;
    pub fn draw(&mut self, time: f32) -> usize;   // length of draw_list(); 0 without a drawable artboard
    pub fn draw_list(&self) -> &[u8];
    pub fn save_json(&self) -> String;
    pub fn export_binary(&self) -> Vec<u8>;
    pub fn editor_block(&self) -> Option<&serde_json::Value>;
    pub fn set_editor_block(&mut self, block: serde_json::Value) -> Result<(), EditError>;
}
```

### WASM API (`vbie-editor-wasm`, Task 7)

```rust
#[wasm_bindgen] pub struct WasmEditor { /* Editor */ }   // + impl Default
#[wasm_bindgen] impl WasmEditor {
    #[wasm_bindgen(constructor)] pub fn new() -> WasmEditor;
    pub fn open(bytes: &[u8]) -> Result<WasmEditor, JsError>;
    pub fn apply(&mut self, commands: &str) -> Result<String, JsError>;   // {"created":[…]}
    pub fn begin(&mut self) -> Result<(), JsError>;
    pub fn commit(&mut self) -> Result<(), JsError>;
    pub fn rollback(&mut self) -> Result<(), JsError>;
    pub fn undo(&mut self) -> Result<bool, JsError>;
    pub fn redo(&mut self) -> Result<bool, JsError>;
    pub fn can_undo(&self) -> bool;
    pub fn can_redo(&self) -> bool;
    pub fn revision(&self) -> u32;
    pub fn query(&mut self, query: &str) -> Result<String, JsError>;
    pub fn draw(&mut self, time: f32) -> usize;
    pub fn draw_list_ptr(&self) -> usize;      // ADR-0005: valid until the next WASM call
    pub fn save_json(&self) -> String;
    pub fn export_binary(&self) -> Vec<u8>;
    pub fn editor_block(&self) -> String;      // JSON text, "null" when absent
    pub fn set_editor_block(&mut self, json: &str) -> Result<(), JsError>;
}
pub fn error_json(e: &EditError) -> String;    // {"code":"unknownId","message":"unknown object 99"}
```

### TS API (`editor/src/core/`, Task 8)

```ts
// types.ts
export type Matrix = [number, number, number, number, number, number];
export type Rect = [number, number, number, number];          // x, y, w, h
export type Pt2 = [number, number];
export type JsonValue = number | string | boolean;
export type Command =
  | { op: 'create'; object: { type: string | number; id?: number; parentId?: number; props?: Record<string, JsonValue> }; index?: number }
  | { op: 'delete'; id: number }
  | { op: 'set'; id: number; key: string | number; value: JsonValue }
  | { op: 'unset'; id: number; key: string | number }
  | { op: 'move'; id: number; parentId?: number; index?: number }
  | { op: 'transform'; ids: number[]; matrix: Matrix };
export interface TreeNode { id: number; type: string; name: string; children: TreeNode[] }
export interface ArtboardInfo { id: number; name: string; width: number; height: number }
export interface PropInfo { value: JsonValue | null; mixed: boolean; animated: boolean }
export interface Bounds { aabb: Rect; obb: { corners: [Pt2, Pt2, Pt2, Pt2]; width: number; height: number; rotation: number } }
export interface EditorBlock { version: 1; selection: number[]; view: { x: number; y: number; zoom: number } }
export class EditorError extends Error { constructor(readonly code: string, message: string) }
export function treeIds(tree: TreeNode | null): Set<number>;   // every id in the tree

// editor-core.ts
export class EditorCore {
  static create(wasm?: InitInput): Promise<EditorCore>;   // inits the module once, new document
  open(bytes: Uint8Array): void;                            // replaces the document; throws EditorError
  reset(): void;                                            // new document
  apply(cmds: Command[]): number[];                         // created ids
  begin(): void; commit(): void; rollback(): void;
  undo(): boolean; redo(): boolean;
  readonly canUndo: boolean; readonly canRedo: boolean;
  readonly revision: number;     // TS counter: +1 when the WASM revision changes and on every open/reset
  readonly generation: number;   // +1 on every open/reset (the viewport zooms to fit on change)
  tree(): TreeNode | null; artboard(): ArtboardInfo | null;
  props(ids: number[]): Record<string, PropInfo>;
  bounds(ids: number[], time?: number): Bounds | null;
  hitTest(x: number, y: number, tolerance: number, time?: number): number[] | null;
  inRect(rect: Rect, time?: number): number[];
  drawList(time: number): Uint8Array;                       // zero-copy view; decode at once (ADR-0005)
  saveJson(block: EditorBlock): string;
  exportBinary(): Uint8Array;
  editorBlock(): unknown;                                   // parsed block or null
  subscribe(listener: () => void): () => void;              // after every revision change
  free(): void;
}
```

Every call that can change the document notifies subscribers when `revision` changed. Errors from WASM (`JSON.parse(e.message)`) become `EditorError`.

### TS UI contracts (Tasks 8–10)

```ts
// store/store.ts
export interface Store<S> { get(): S; set(patch: Partial<S> | ((s: S) => Partial<S>)): void; subscribe(l: () => void): () => void }
export function createStore<S>(initial: S): Store<S>;
export function useStore<S, T>(store: Store<S>, select: (s: S) => T): T;   // useSyncExternalStore; select returns a state field, never a new object
// store/ui.ts
export interface Camera { x: number; y: number; zoom: number }
export type ToolName = 'select' | 'hand';
export interface UiState { tool: ToolName; selection: number[]; camera: Camera; fileName: string; status: string }
export const initialUi: UiState;   // { tool: 'select', selection: [], camera: { x: 0, y: 0, zoom: 1 }, fileName: 'Untitled', status: '' }
// tools/tool.ts (Task 9)
export interface PointerIn { x: number; y: number; shift: boolean; alt: boolean; mod: boolean; down: boolean } // canvas CSS px; mod = ⌘ or Ctrl
export interface KeyIn { key: string; code: string; shift: boolean; alt: boolean; mod: boolean }
export interface Tool {
  down(p: PointerIn): void; move(p: PointerIn): void; up(p: PointerIn): void; cancel(): void;
  key?(k: KeyIn): boolean;                                  // true = handled
  cursor(p: PointerIn): string;
  overlay?(ctx: CanvasRenderingContext2D, camera: Camera): void;  // screen space, CSS px
}
```

Colors (canvas, from Figma's dark UI): canvas `#1e1e1e`, artboard `#ffffff`, accent `#0d99ff`. CSS variables in `editor/src/app/theme.css`: `--bg-canvas: #1e1e1e; --bg-panel: #2c2c2c; --border: #444444; --text: #ffffff; --text-dim: #b3b3b3; --accent: #0d99ff; --font: 11px Inter, system-ui, sans-serif`.

## Review Focus

1. Resizing through zero or past the anchor (the box flips): singular matrices must not error, and the next move must recover → Task 6 `scale_through_zero_recovers`, `flip_keeps_rotation_and_negates_scale`; Task 10 `resize_past_the_anchor_flips`.
2. A file with no artboard or a zero-size artboard: draw is empty, queries return `null`/`[]`, nothing panics → Task 5 `no_artboard_draws_nothing_and_queries_are_empty`; Task 9 `render_without_artboard_paints_canvas_only`.
3. Undo/redo or open removes objects that are selected: the selection must be pruned before the next query (a stale id is an `unknownId` error) → Task 10 `undo_prunes_selection`; Task 11 `open_restores_or_clears_selection`.
4. A foreign or old `editor` block (missing, not an object, unknown version) must neither block opening nor restore garbage → Task 6 `non_object_editor_block_is_ignored_on_open`; Task 11 `restore_ignores_unknown_editor_block`.
5. A saved editor file must still load in every runtime and stay canonical v1 → Task 6 `saved_json_loads_in_runtime`, `save_json_without_block_is_canonical`.

---

## File Structure

```
core/crates/vbie-format/src/{lib.rs, check.rs, json.rs}, tests/check.rs                         # T1
core/crates/vbie-runtime/src/{file.rs, instance.rs, model/scene.rs, emit/clip.rs, build/scene.rs, animation/player.rs, lib.rs}, tests/instance.rs  # T1
core/Cargo.toml (members), AGENTS.md, core/AGENTS.md                                           # T2, T7
core/crates/vbie-editor-core/{Cargo.toml, src/lib.rs, src/error.rs, src/doc.rs, src/command.rs}   # T2
core/crates/vbie-editor-core/src/edit/{mod.rs, tests.rs}                                       # T3
core/crates/vbie-editor-core/src/{history.rs, editor.rs}, tests/editor.rs                      # T4
core/crates/vbie-editor-core/src/{preview.rs, geom.rs, query.rs}, tests/query.rs                # T5
core/crates/vbie-editor-core/src/{transform.rs, io.rs}, tests/{transform.rs, io.rs}             # T6
core/crates/vbie-editor-wasm/{Cargo.toml, src/lib.rs}, scripts/build-editor-wasm.sh, .gitignore  # T7
pnpm-workspace.yaml, editor/{package.json, index.html, vite.config.ts, tsconfig.json, AGENTS.md}  # T8
editor/src/{main.tsx, app/App.tsx, app/theme.css, core/types.ts, core/editor-core.ts, store/store.ts, store/ui.ts}  # T8
editor/test/{store.test.ts, editor-core.test.ts}                                               # T8
runtimes/web/{package.json, src/render/index.ts}                                               # T9
editor/src/{viewport/camera.ts, viewport/render.ts, viewport/Viewport.tsx, tools/tool.ts, tools/hand.ts, app/shortcuts.ts}  # T9
editor/test/{camera.test.ts, render.test.ts, hand.test.ts, shortcuts.test.ts}                  # T9
editor/src/{tools/handles.ts, tools/select.ts, viewport/overlay.ts, app/selection.ts}, editor/test/{handles.test.ts, select.test.ts}  # T10
editor/src/{panels/LayersPanel.tsx, panels/DesignPanel.tsx, panels/design.ts, io/files.ts, io/view.ts, app/Toolbar.tsx}  # T11
editor/test/{layers.test.tsx, design.test.ts, files.test.ts, view.test.ts}                     # T11
```

---

### Task 1: `validate`, value JSON helpers, `File::from_document`, `Instance::seek`, `Instance::nodes`

**Files:**
- Modify: `core/crates/vbie-format/src/{lib.rs, check.rs, json.rs}`, `core/crates/vbie-runtime/src/{lib.rs, file.rs, instance.rs, model/scene.rs, emit/clip.rs, build/scene.rs, animation/player.rs}`
- Test: `core/crates/vbie-format/tests/check.rs`, `core/crates/vbie-runtime/tests/instance.rs`

**Interfaces:**
- Produces (Contracts "Rust API"): `vbie_format::{validate, value_from_json, value_to_json}`; `File::from_document`; `Instance::seek`; `Instance::nodes` and `vbie_runtime::NodeView` (re-exported from `lib.rs`).
- `validate`: `objects.len() > MAX_OBJECTS` → `TooManyObjects(len)`; any `Value::Float` not finite → `InvalidNumber { id, field }` (field = the property name); then `check(doc, &mut report, &[])`; returns the `LoadReport` (all zero).
- `value_from_json` / `value_to_json` are today's `parse_value` / `push_value` made public (no behavior change for the readers).
- `File::from_bytes` becomes `Ok(Self::from_document(&vbie_format::from_bytes(bytes)?.0))`.
- `AnimationPlayer::seek(&mut self, t: f32)`: `time = clamp(t, 0, duration)` (NaN → 0), direction forward.
- `seek`: `Some(i)` out of range → `false`, nothing changed. Otherwise floats/colors reset to the artboard's base slots, `animation`/`player` set (`None` → no player), `PathCache` rebuilt for that animation's keyed properties, the pose applied; returns `true`.
- `NodeDef` gains `id: u32` (object id, set in `SceneBuilder::node`). `world_transforms` moves from `emit/clip.rs` to `model/scene.rs` as `pub(crate)` (clip imports it). `nodes()` walks `roots`/`children` depth-first.

- [ ] **Step 1: Write failing tests**
  - `tests/check.rs` `validate_checks_count_finiteness_and_structure`: bounce read with `from_bytes` → `validate(&mut doc) == Ok(LoadReport::default())`; with `Rect` id 3's `width` property removed → `Err(MissingProperty { id: 3, field: "width" })`; with Shape 2's `x` set to `Value::Float(f32::NAN)` → `Err(InvalidNumber { id: 2, field: "x" })`; a document of `MAX_OBJECTS + 1` Shapes → `Err(TooManyObjects(100_001))`.
  - `tests/check.rs` `value_json_helpers_match_the_file_syntax`: `value_from_json(prop_by_name("fillRule"), "\"evenodd\"", 1) == Ok(Some(Value::Enum(1)))` and `value_to_json(.., &Value::Enum(1)) == "\"evenodd\""`; `property` `"\"x\""` → `Some(Value::Uint(4))`, `"\"nope\""` → `Ok(None)`; `color` `"\"#FF112233\""` → `Color(0xFF11_2233)` and back to `"\"#FF112233\""`; `x` `"1e39"` → `Err(InvalidNumber { id: 1, field: "x" })`.
  - `tests/instance.rs` `from_document_draws_like_from_bytes`: `File::from_document(&from_bytes(bounce)?.0)` → a fresh instance drawn at the artboard size equals `fixtures/golden/bounce/t0000.bin`.
  - `tests/instance.rs` `seek_matches_advance`: bounce instance: `seek(Some(0), 0.5)` → draw == `golden/bounce/t0500.bin`; `seek(Some(0), 5.0)` → `t1000.bin`; `seek(Some(0), f32::NAN)` → `t0000.bin`; `seek(Some(1), 0.0) == false`.
  - `tests/instance.rs` `seek_none_is_the_base_pose`: inline file: Shape x 10 with a Rect, Animation keying `x` 50 @0 → 100 @1; after `new` → `nodes()[0].world.0[4] == 50.0`; after `seek(None, 0.7)` → `10.0`.
  - `tests/instance.rs` `nodes_report_world_geometry_and_paint`: bounce → one view: `id 2`, `world.0 == [1., 0., 0., 1., 100., 40.]` (compare with `==` per element, `-0.0 == 0.0`), geometry point bounds `(-50, -25)…(50, 25)`, `fill == Some(FillRule::NonZero)`, `stroke == 0.0`. groups → ids `[2, 3, 4, 8, 9, 13, 17, 18, 22, 26, 27]`, `geometry.is_none()` for 2, 3, 8, 17, 26, id 13 `world.0[4..] == [320., 100.]`. images → id 3 geometry == `Path::rect(80., 80.)`, `world.0[4..] == [60., 80.]`. shapes → id 18 `stroke == 4.0`.
- [ ] **Step 2:** `cargo test -p vbie-format -p vbie-runtime` → FAIL (functions not defined).
- [ ] **Step 3: Implement** the interfaces above.
- [ ] **Step 4: Verify** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → PASS; `git status --porcelain ../fixtures/golden ../fixtures/golden-img` → empty; coverage command (Global Constraints, without the editor flag) → PASS.
- [ ] **Step 5: Commit** `feat(core): add validate, from_document, seek and node views for the editor` (+ Co-Authored-By line).

---

### Task 2: `vbie-editor-core` skeleton — edit document, commands, per-command validation

**Files:**
- Create: `core/crates/vbie-editor-core/{Cargo.toml, src/lib.rs, src/error.rs, src/doc.rs, src/command.rs}`
- Modify: `core/Cargo.toml` (member `crates/vbie-editor-core`), `AGENTS.md` (repo map, layer rule, coverage command), `core/AGENTS.md` (layer 6 `vbie-editor-core`: document, commands, history, queries for the editor; depends on `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`)
- Test: unit tests in `src/command.rs`

**Interfaces:**
- Cargo: `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw` by path; `thiserror`, `serde`, `serde_json` from the workspace; `[lints] workspace = true`.
- Produces: `EditError` with `pub fn code(&self) -> &'static str` (Contracts table).
- Produces `doc.rs`: `pub struct EditDocument` (a `Document` + id → flat position map) with `new(Document)`, `document() -> &Document`, `get(id) -> Option<&Object>`, `position(id) -> Option<usize>`, `next_id() -> u32` (max + 1, 1 when empty), `children(parent: Option<u32>) -> Vec<u32>` (file order; `None` = parentless), `pub(crate) insert(at, Object)`, `pub(crate) remove(at) -> Object`, `pub(crate) object_mut(id) -> Option<&mut Object>` (insert/remove reindex — `// ponytail:` O(n) per structural edit).
- Produces `command.rs`:
  ```rust
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(tag = "op", rename_all = "camelCase")]
  pub enum Command {
      Create { object: NewObject, #[serde(default)] index: Option<usize> },
      Delete { id: u32 },
      Set { id: u32, key: Key, value: serde_json::Value },
      Unset { id: u32, key: Key },
      Move { id: u32, #[serde(rename = "parentId", default)] parent_id: Option<u32>, #[serde(default)] index: Option<usize> },
  }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase", deny_unknown_fields)]
  pub struct NewObject { #[serde(rename = "type")] pub type_name: Key, pub id: Option<u32>, pub parent_id: Option<u32>, #[serde(default)] pub props: serde_json::Map<String, serde_json::Value> }
  #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
  #[serde(untagged)]
  pub enum Key { Number(u16), Name(String) }
  pub fn parse_commands(json: &str) -> Result<Vec<Command>, EditError>;   // serde error text → BadCommand
  pub(crate) enum Resolved {
      Create { object: Object, index: Option<usize> },   // object carries id and parentId properties first
      Delete { id: u32 },
      Put { id: u32, key: u16, value: Option<Value> },   // Set = Some, Unset = None
      Move { id: u32, parent: Option<u32>, index: Option<usize> },
  }
  pub(crate) fn resolve(doc: &EditDocument, cmd: &Command) -> Result<Resolved, EditError>;
  ```
- `resolve` checks, in this order: id exists; type exists; key exists; key not `id`/`parentId` (`ReadOnlyKey`); key owned by the type (`NotOwned`); value parses for the kind (error mapping in Contracts); `Unset` of a required key → `RequiredKey`; parent exists, parent type in the type's `parents` (`WrongParent`), parentless type given a parent → `NoParentAllowed`, type with parents given none → `WrongParent`; explicit id unused (`DuplicateId`); `Move` target not the object or one of its descendants (`Cycle`).

- [ ] **Step 1: Write failing tests** (`src/command.rs`; documents from `fixtures/bounce.vbie.json` and `fixtures/groups.vbie.json` via `include_str!`)
  - `names_and_keys_resolve_alike`: `{"op":"set","id":3,"key":"cornerRadius","value":4}` and `"key":100` both → `Put { id: 3, key: 100, value: Some(Float(4.0)) }`; `{"op":"create","object":{"type":"Shape","parentId":1,"props":{"name":"N"}}}` and the same with `"type":100` resolve to the same object: type 100, properties `[id 14, parentId 1, name "N"]` in that order.
  - `values_follow_the_file_syntax`: Fill 4 `fillRule` `"evenodd"` → `Enum(1)`; SolidColor 5 `color` `"#FF000000"` → `Color(0xFF00_0000)`; KeyedProperty 8 `property` `"x"` → `Uint(4)`.
  - `each_rule_has_its_error` — `(command JSON, code, Display)` table on bounce unless noted:
    - create `type "Blob"` parent 1 → `unknownType`, `unknown type "Blob"`
    - set 3 `cornerRadiusX` → `unknownProperty`, `unknown property "cornerRadiusX"`
    - set 2 `cornerRadius` 4 → `notOwned`, `Shape has no property "cornerRadius"`
    - set 3 `width` `"wide"` → `wrongKind`, `property "width" expects a number value`
    - set 3 `width` `1e39` → `nonFinite`, `property "width" must be a finite number`
    - set 4 `fillRule` `"zigzag"` → `wrongKind`; set 5 `color` `"red"` → `wrongKind`; set 8 `property` `"nope"` → `unknownProperty`
    - create `Rect` parent 1 → `wrongParent`, `Rect must be a child of Shape`
    - create `Animation` parent 1 → `noParentAllowed`, `Animation takes no parent`
    - create `Shape` without parent → `wrongParent`, `Shape must be a child of Artboard or Group`
    - set 99 `x` 1 → `unknownId`, `unknown object 99`; create Shape parent 99 → `unknownId`
    - create Shape id 2 parent 1 → `duplicateId`, `object id 2 already exists`
    - set 2 `id` 7 and set 2 `parentId` 1 → `readOnlyKey`; create Shape parent 1 props `{"parentId":1}` → `readOnlyKey`
    - unset 3 `width` → `requiredKey`, `property "width" is required`
    - groups: move 2 parent 3 → `cycle`, `object 2 cannot move into its own subtree`
    - `[{"op":"explode"}]`, `{"op":"set"}` (not an array) and create with `object.colour` → `badCommand`
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** the interfaces above. AGENTS.md: repo map lists `vbie-editor-core`; layer rule line `vbie-editor-core` -> `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`; "No runtime crate depends on an editor crate."; coverage line and command include `vbie-editor-core`.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt → PASS; full coverage command (with `--package vbie-editor-core`) → PASS; `cargo tree -i vbie-editor-core --workspace -e normal` → only `vbie-editor-core`.
- [ ] **Step 5: Commit** `feat(editor-core): add the edit document and validated commands` (+ Co-Authored-By line).

---

### Task 3: Apply with exact inverses — create, delete (cascade), set, unset, move

**Files:**
- Create: `core/crates/vbie-editor-core/src/edit/{mod.rs, tests.rs}`
- Modify: `core/crates/vbie-editor-core/src/lib.rs`

**Interfaces:**
- Consumes: `EditDocument`, `Resolved`, `resolve` (Task 2).
- Produces:
  ```rust
  pub(crate) enum Undo {
      Insert { at: usize, object: Object },          // re-insert a removed object
      Remove { at: usize },                           // remove an inserted object
      Prop { id: u32, key: u16, old: Option<(usize, Value)> }, // put back at index, or remove the key
  }
  pub(crate) fn apply(doc: &mut EditDocument, r: Resolved, created: &mut Vec<u32>) -> Vec<Undo>; // records in application order
  pub(crate) fn revert(doc: &mut EditDocument, u: Undo) -> Undo;   // returns the record that re-applies it
  pub(crate) fn revert_step(doc: &mut EditDocument, step: Vec<Undo>) -> Vec<Undo>; // back to front; result is the opposite step
  impl Undo { pub(crate) fn prop_key(&self) -> Option<(u32, u16)> }  // for coalescing (Task 4)
  ```
- `Put` on an existing key replaces it in place; on a new key appends; `None` removes it. Placement per Call 6, cascade per Call 7, move per Call 9.

- [ ] **Step 1: Write failing tests** (`edit/tests.rs`; helper `round_trip(doc, cmd)` = resolve + apply, assert changed, `revert_step`, assert `document() == before`, `write_json` equal, every id's `position` correct)
  - `create_appends_with_next_id`: bounce, create Shape parent 1 props `{name "New", x 5}` → created `[14]`, last in the flat list, `children(Some(1)) == [2, 14]`; round trip.
  - `create_at_index_inserts_before_that_sibling`: groups, create Shape parent 1 index 1 → id 41, `children(Some(1)) == [2, 41, 8, 17, 22, 26]`, flat position 7.
  - `delete_cascades_descendants_and_required_refs`: groups delete 2 → removed exactly `{2, 3, 4, 5, 6, 7, 32, 33, 34}`, 31 objects left; delete 27 → removed `{27, 28, 29, 30, 38, 39, 40}`; round trips.
  - `delete_unsets_optional_refs`: bounce delete 7 → Keyframe 9 has no `interp`, 12 objects; round trip restores `interp` at its original property index (`write_json` equal).
  - `set_replaces_in_place_and_new_keys_append`: bounce set 2 `y` 50 → `y` keeps its index; set 2 `opacity` 0.5 → appended last; unset 2 `name`; each round trips.
  - `move_reparents_and_reorders`: groups move 13 parent 1 index 0 → `children(Some(1)) == [13, 2, 8, 17, 22, 26]`, `children(Some(8)) == [9]`; move 9 parent 8 index 1 → `children(Some(8)) == [13, 9]`; round trips.
  - `every_object_round_trips_on_kitchen_sink`: for every id in `fixtures/kitchen-sink.vbie.json`: delete, and for Group/Shape/Image also set `x` 1.5, unset `name`, move to parent 1 index 0 → each round trips.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** `edit/mod.rs` per the interfaces.
- [ ] **Step 4: Verify** `cargo test -p vbie-editor-core`, clippy, fmt, coverage command → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): apply commands with exact inverses` (+ Co-Authored-By line).

---

### Task 4: Transactions, history and the `Editor` facade

**Files:**
- Create: `core/crates/vbie-editor-core/src/{history.rs, editor.rs}`, `core/crates/vbie-editor-core/tests/editor.rs`
- Modify: `core/crates/vbie-editor-core/src/lib.rs` (`pub use editor::Editor`)

**Interfaces:**
- Consumes: `apply`, `revert_step`, `Undo::prop_key` (Task 3); `resolve` (Task 2); `vbie_format::validate` (Task 1).
- Produces (`history.rs`): `pub(crate) struct Transaction { records: Vec<Undo>, touched: HashSet<(u32, u16)> }` with `push(&mut self, u: Undo)` dropping a `Prop` whose key is already touched (Call 11); `pub(crate) struct History { undo: VecDeque<Vec<Undo>>, redo: Vec<Vec<Undo>> }` with `push(step)` (clears redo, drops the oldest past `MAX_STEPS = 200`), `undo(doc) -> bool`, `redo(doc) -> bool`.
- Produces (`editor.rs`): `Editor::{new, default, open, document, revision, apply, begin, commit, rollback, undo, redo, can_undo, can_redo}` (Contracts). `open` = `vbie_format::from_bytes` (error → `BadFile`) + `EditDocument::new`. Batch atomicity and commit validation per Call 10.

- [ ] **Step 1: Write failing tests** (`tests/editor.rs`, public API only; `cmds(json)` helper = `parse_commands`)
  - `apply_outside_a_transaction_is_one_step`: bounce, apply `[set 2 x 10, set 2 y 20]` → `can_undo`; `undo() == Ok(true)` → document equals the opened one; `redo() == Ok(true)` → x 10, y 20.
  - `batch_is_atomic`: apply `[set 2 x 10, set 99 x 1]` → `Err(UnknownId(99))`, document unchanged, `!can_undo()`, revision unchanged.
  - `commit_validates_and_rolls_back`: `begin`; apply `[create Rect parent 2]` → `Ok([14])`; `commit()` → `Err(e)` with `e.code() == "invalid"` and `e.to_string() == "invalid document: object 14 is missing required property \"width\""`; document equals the opened one; `begin()` works again.
  - `set_coalesces_in_a_transaction`: `begin`; set 2 x 1, x 2, x 3 (three applies); `commit`; one `undo` → x back to 100, `!can_undo()`.
  - `rollback_restores`: `begin`; apply create + delete; `rollback()` → document equal, `!can_undo()`.
  - `new_step_clears_redo`; `empty_commit_adds_no_step`; `undo_and_redo_on_empty_history_return_false`.
  - `history_keeps_200_steps`: 201 applies of set 2 x `i` (i = 1..=201) → 200 undos return `true`, the 201st `false`, x == 1.
  - `transaction_state_errors`: `commit()`/`rollback()` without begin → `NoTransaction`; `begin` twice → `TransactionOpen`; `undo`/`redo` while open → `TransactionOpen`.
  - `revision_counts_document_changes`: +1 per successful apply, undo, redo and rollback that reverted records; unchanged by `begin`, a failed apply, an empty rollback, `undo` returning false.
  - `new_has_one_artboard` and `open_rejects_garbage` (`Editor::open(b"nope")` → code `badFile`, Display `cannot open file: not a vbie file`).
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** `history.rs` and `editor.rs`.
- [ ] **Step 4: Verify** `cargo test -p vbie-editor-core`, clippy, fmt, coverage command → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): add transactions and undo history` (+ Co-Authored-By line).

---

### Task 5: Preview and queries — draw, tree, artboard, props, bounds, hitTest, inRect

**Files:**
- Create: `core/crates/vbie-editor-core/src/{preview.rs, geom.rs, query.rs}`, `core/crates/vbie-editor-core/tests/query.rs`
- Modify: `core/crates/vbie-editor-core/src/{editor.rs, lib.rs}`

**Interfaces:**
- Consumes: `File::from_document`, `Instance::{seek, nodes}`, `NodeView` (Task 1); `Editor` (Task 4).
- Produces (`query.rs`): `#[derive(Deserialize)] #[serde(tag = "query", rename_all = "camelCase")] pub enum Query { Tree, Artboard, Props { ids: Vec<u32> }, Bounds { ids: Vec<u32>, #[serde(default)] time: f32 }, HitTest { x: f32, y: f32, #[serde(default)] time: f32, #[serde(default)] tolerance: f32 }, InRect { rect: [f32; 4], #[serde(default)] time: f32 } }`; `parse_query` (`BadQuery`); `Editor::query`, `Editor::draw`, `Editor::draw_list` (Contracts; Calls 15–17).
- Produces (`preview.rs`): `pub(crate) struct Preview` — dirty flag set by every document change in `Editor`; `instance(&mut self, doc: &Document, time: f32) -> Option<&mut Instance>` (rebuild when dirty, `seek(None, time)`; `None` without an artboard).
- Produces (`geom.rs`): `path_aabb(path: &Path, m: Mat2D) -> Option<[f32; 4]>` (min x, min y, max x, max y of the mapped path with cubic extrema; `None` for no points), `flatten(path, m) -> Vec<Vec<[f32; 2]>>` (16 segments per cubic, closed contours end at their start), `contains(polys, p, rule) -> bool`, `distance(polys, p) -> f32`.

- [ ] **Step 1: Write failing tests** (`tests/query.rs`; floats compared within `1e-3`)
  - `draw_matches_the_runtime_golden`: `Editor::open(bounce).draw(0.0)` → `draw_list()` equals `fixtures/golden/bounce/t0000.bin`; same for `shapes` (`golden/shapes/t0000.bin`).
  - `draw_follows_edits_and_undo`: bounce, apply set 2 x 120 → the decoded draw list's second `TRANSFORM` has `tx == 120`; undo → `draw_list()` equals `t0000.bin` again (each change rebuilds a fresh instance, so its first draw defines every path).
  - `tree_and_artboard`: groups → tree root `{id 1, type "Artboard", name "Groups"}` with children ids `[2, 8, 17, 22, 26]`, node 2 → `[3]`, node 3 → `[4]`, node 4 → `[]`; `artboard` → `{"id":1,"name":"Groups","width":400.0,"height":400.0}`.
  - `props_values_defaults_mixed_animated`: bounce `[2]` → `x {value 100, mixed false, animated false}`, `y {value 40, animated true}`, `rotation {value 0, animated true}`, `opacity {value 1}` (default), `name {value "Box"}`, no `id`/`parentId` keys; groups `[9, 13]` → `x {value null, mixed true}`, `y {value 0, mixed false}`; `[99]` → `unknownId`.
  - `bounds_single_multi_rotated`: bounce `[2]` → `aabb [50, 15, 100, 50]`, obb corners `[[50,15],[150,15],[150,65],[50,65]]`, width 100, height 50, rotation 0; groups `[8]` → `aabb [280, 80, 60, 40]`; groups `[9, 22]` → `aabb [280, 80, 40, 240]`, obb rotation 0; groups `[4]` → obb width 30, height 30, rotation 0.3; shapes `[6]` (Ellipse 80 × 50 at (160, 60)) → `aabb [120, 35, 80, 50]` (tight cubic bounds); a Group created empty → `null`.
  - `hit_test_topmost_with_chain_and_tolerance`: groups `(310, 100)` → `[13, 8]` (Green over Red); `(285, 100)` → `[9, 8]`; `(10, 10)` → `null`; bounce `(151, 40)` tolerance 0 → `null`, tolerance 2 → `[2]`; shapes (Shape 18: open stroked-only path, stroke 4, apex at (160, 140)) `(160, 170)` → `null`, `(160, 141)` → `[18]`; images `(60, 80)` → `[3]`.
  - `in_rect_returns_touching_top_level_ids`: groups `[250, 50, 100, 100]` → `[8]`; `[350, 150, -100, -100]` → `[8]`; `[0, 0, 400, 400]` → `[2, 8, 17, 22, 26]`.
  - `no_artboard_draws_nothing_and_queries_are_empty` (Review Focus 2): a document with only an Animation → `draw(0.0) == 0`, tree/artboard/bounds `null`, hitTest `null`, inRect `[]`; a 0 × 0 artboard → `draw == 0`, tree present.
  - `bad_query`: `{"query":"nope"}` → `badQuery`.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** per the interfaces and Calls 15–17.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, coverage command → PASS; goldens untouched.
- [ ] **Step 5: Commit** `feat(editor-core): add preview and geometry queries` (+ Co-Authored-By line).

---

### Task 6: `transform` command; open/save with the editor block; binary export

**Files:**
- Create: `core/crates/vbie-editor-core/src/{transform.rs, io.rs}`, `core/crates/vbie-editor-core/tests/{transform.rs, io.rs}`
- Modify: `core/crates/vbie-editor-core/src/{command.rs, editor.rs, lib.rs}`

**Interfaces:**
- Consumes: `Editor`, preview `nodes()` (Task 5); `resolve`/`apply` (Tasks 2–3).
- Produces: `Command::Transform { ids: Vec<u32>, matrix: [f32; 6] }` (JSON `{"op":"transform","ids":[…],"matrix":[…]}`), expanded in `transform.rs` to `Resolved::Put`s per Call 12 (`pub(crate) fn expand(doc: &EditDocument, nodes: &[NodeView], ids: &[u32], m: [f32; 6]) -> Result<Vec<Resolved>, EditError>`; local matrix = `Mat2D::from_trs(x, y, rotation, scaleX, scaleY) · T(−originX, −originY)` from the object's values with registry defaults).
- Produces (`io.rs`): `Editor::{save_json, export_binary, editor_block, set_editor_block}`; `open` keeps the root `"editor"` value when it is a JSON object (Call 19). `save_json` with a block = `write_json` text without its final `"\n}\n"` + `",\n  \"editor\": "` + `serde_json::to_string(block)` + `"\n}\n"`.

- [ ] **Step 1: Write failing tests**
  - `tests/transform.rs` (`world(ed, id)` = `M·W` checked through `bounds`/props; floats within `1e-4`):
    - `translate_sets_x_y_only`: bounce `transform [2] [1,0,0,1,10,-5]` → props x 110, y 35; no `scaleX`/`rotation` property added (`write_json` contains no `"scaleX"`); one undo restores the document.
    - `nested_translate_moves_in_artboard_space`: groups `transform [4] [1,0,0,1,10,0]` → `bounds [4]` aabb shifted by exactly (10, 0).
    - `rotate_about_center`: bounce, M = `[0,1,-1,0,140,-60]` (90° about (100, 40)) → rotation π/2, x 100, y 40.
    - `scale_about_corner`: bounce, M = `[2,0,0,2,-50,-15]` → scaleX 2, scaleY 2, x 150, y 65, aabb `[50, 15, 200, 100]`.
    - `origin_is_kept`: groups `transform [2] [1,0,0,1,10,0]` → x 110, originX still 20.
    - `rotation_unwraps_to_the_nearest_turn`: set 2 rotation 6.2, then rotate by 0.2 rad about its center → rotation ≈ 6.4.
    - `flip_keeps_rotation_and_negates_scale` (Review Focus 1): bounce M = `[-1,0,0,1,200,0]` → rotation 0, scaleX −1, scaleY 1, x 100.
    - `scale_through_zero_recovers` (Review Focus 1): `begin`; M = `[0,0,0,1,50,0]` → scaleX 0, rotation 0; `rollback`; `begin`; M = `[-0.5,0,0,1,75,0]` → aabb `[0, 15, 50, 50]`; `commit`; one undo restores the document.
    - `selection_is_normalized_and_checked`: groups `[2, 3]` → only object 2 changes; `[5]` → `notTransformable`, `object 5 has no transform`; matrix with `NaN` → `nonFinite`; `[1,0,0,1,0,0]` → no step (`!can_undo()`).
  - `tests/io.rs`:
    - `save_json_without_block_is_canonical` (Review Focus 5): `Editor::open(bounce).save_json()` equals `fixtures/bounce.vbie.json` byte for byte.
    - `editor_block_round_trips`: `set_editor_block(json!({"version":1,"selection":[2],"view":{"x":0,"y":0,"zoom":1}}))` → `save_json()` ends with `"  ],\n  \"editor\": {\"selection\":[2],\"version\":1,\"view\":{\"x\":0,\"y\":0,\"zoom\":1}}\n}\n"`; reopened → same block, same document.
    - `saved_json_loads_in_runtime` (Review Focus 5): `vbie_runtime::File::from_bytes(save_json with block)` is `Ok`; `vbie_format::read_json` gives the same `Document`.
    - `non_object_editor_block_is_ignored_on_open` (Review Focus 4): a file with `"editor": 5` opens, `editor_block() == None`; `set_editor_block(json!([1]))` → `badEditorBlock`.
    - `binary_export_reopens_equal`: `Editor::open(&export_binary())` → equal document, no block; an empty document (`objects: []`) saves with `"objects": []` and the block inserted correctly.
- [ ] **Step 2:** `cargo test -p vbie-editor-core` → FAIL.
- [ ] **Step 3: Implement** per the interfaces and Calls 12, 19.
- [ ] **Step 4: Verify** `cargo test --workspace`, clippy, fmt, coverage command → PASS.
- [ ] **Step 5: Commit** `feat(editor-core): add the transform command and editor-block save` (+ Co-Authored-By line).

---

### Task 7: `vbie-editor-wasm` and its build script

**Files:**
- Create: `core/crates/vbie-editor-wasm/{Cargo.toml, src/lib.rs}`, `scripts/build-editor-wasm.sh`
- Modify: `core/Cargo.toml` (member), `.gitignore` (`editor/src/wasm/`), `AGENTS.md` (repo map, layer rule `vbie-editor-wasm` -> `vbie-editor-core`, command `scripts/build-editor-wasm.sh`), `core/AGENTS.md` (layer 7)

**Interfaces:**
- Consumes: the whole `Editor` API, `parse_commands`, `parse_query`, `EditError::code` (Tasks 2–6).
- Produces: Contracts "WASM API". Cargo: `crate-type = ["cdylib", "rlib"]`; deps `vbie-editor-core` (path), `wasm-bindgen = "0.2"`, `serde_json` (workspace); `[package.metadata.wasm-pack.profile.release] wasm-opt = false` as in `vbie-wasm`. Every fallible method is a private `*_json(&mut self, …) -> Result<String | (), EditError>` plus a `#[wasm_bindgen]` wrapper doing `.map_err(|e| JsError::new(&error_json(&e)))` (JsError cannot be built natively, so tests call the private methods).
- Script: `wasm-pack build core/crates/vbie-editor-wasm --target web --out-dir ../../../editor/src/wasm --release` (same shape as `scripts/build-wasm.sh`, executable).

- [ ] **Step 1: Write failing tests** (`src/lib.rs`)
  - `error_json_has_code_and_message`: `error_json(&EditError::UnknownId(99)) == r#"{"code":"unknownId","message":"unknown object 99"}"#`.
  - `apply_query_draw_round_trip`: `WasmEditor::open(bounce)`, `apply_json(r#"[{"op":"create","object":{"type":"Shape","parentId":1}}]"#) == Ok(r#"{"created":[14]}"#)`; `query_json(r#"{"query":"artboard"}"#)` parses to `{"id":1,"name":"Main","width":200.0,"height":200.0}`; `undo` → `true`.
  - `draw_reports_length_and_address`: `draw(0.0)` equals `draw_list().len()` of the inner editor and `> 0`; `draw_list_ptr() == inner.draw_list().as_ptr() as usize`.
  - `editor_block_text`: new editor → `editor_block() == "null"`; after `set_editor_block_json(r#"{"version":1}"#)` → `r#"{"version":1}"#`; `"[1"` → `BadEditorBlock`.
- [ ] **Step 2:** `cargo test -p vbie-editor-wasm` → FAIL.
- [ ] **Step 3: Implement** the crate, script, ignores and AGENTS lines.
- [ ] **Step 4: Verify**
  - `cargo test --workspace`, clippy, fmt → PASS.
  - `scripts/build-editor-wasm.sh` → `editor/src/wasm/vbie_editor_wasm{.js,_bg.wasm,.d.ts}` exist and `git status --porcelain editor` is empty (ignored).
  - `cargo tree -i vbie-editor-core --workspace -e normal` → only `vbie-editor-core` and `vbie-editor-wasm`; `scripts/build-wasm.sh` then `ls -l runtimes/web/src/wasm/vbie_wasm_bg.wasm` → same size as before the task.
- [ ] **Step 5: Commit** `feat(editor-wasm): expose the editor core to the web with a zero-copy draw list` (+ Co-Authored-By line).

---

### Task 8: `editor/` scaffold — Figma-like layout, core bridge, UI store, AGENTS.md

**Files:**
- Create: `editor/{package.json, index.html, vite.config.ts, tsconfig.json, AGENTS.md}`, `editor/src/{main.tsx, app/App.tsx, app/theme.css, core/types.ts, core/editor-core.ts, store/store.ts, store/ui.ts}`, `editor/test/{store.test.ts, editor-core.test.ts}`
- Modify: `pnpm-workspace.yaml` (add `editor`), `AGENTS.md` (repo map `editor/`; commands `scripts/build-editor-wasm.sh`, `pnpm --filter @vbie/editor dev|test|build`, `pnpm --filter @vbie/editor exec tsc --noEmit`, `pnpm --filter @vbie/editor lint`), `pnpm-lock.yaml`

**Interfaces:**
- Consumes: WASM API (Task 7) from `editor/src/wasm/vbie_editor_wasm.js` (`init` default export returns `InitOutput` with `memory`).
- Produces: Contracts "TS API" and "TS UI contracts" (`store.ts`, `ui.ts`). `EditorCore` keeps the module `memory` from `init` and builds `drawList` as `new Uint8Array(memory.buffer, ptr, len)` read after `draw` (ADR-0005).
- `package.json`: `"name": "@vbie/editor"`, private, `"type": "module"`, scripts `dev: vite`, `build: vite build`, `test: vitest run`, `lint: eslint src test`; dependencies `react`, `react-dom`; devDependencies `@types/node`, `@types/react`, `@types/react-dom`, `vite`, `vitest` (versions in Global Constraints). `vite.config.ts` = `defineConfig({ esbuild: { jsx: 'automatic' }, test: { environment: 'node' } })` from `vitest/config`. `tsconfig.json` as `examples/web-gallery`'s, including `src`, `test`, `vite.config.ts`.
- `App({ core, ui }: { core: EditorCore; ui: Store<UiState> })`: CSS grid — toolbar (top, 40 px: tool buttons ▸ Move (V), ✋ Hand (H); file name; nothing else yet), layers (left, 240 px), canvas (center, placeholder `div.canvas`), design (right, 240 px). `theme.css` holds the Contracts variables; `body` background `var(--bg-panel)`, color `var(--text)`, font `var(--font)`.
- `main.tsx`: `const core = await EditorCore.create(); createRoot(#root).render(<App core={core} ui={createStore(initialUi)} />)`.
- `editor/AGENTS.md`: purpose; folder map (spec "Editor app structure"); the rules (Global Constraints "Editor rules"); `src/wasm/` is generated by `scripts/build-editor-wasm.sh` (git-ignored, build it before `tsc`/tests); `drawList` view rule (ADR-0005); commands.

- [ ] **Step 1: Write failing tests**
  - `store.test.ts` `set_merges_and_notifies`: `createStore({a: 1, b: 2})`, `set({a: 3})` → `get()` is `{a: 3, b: 2}`, listener called once; `set(s => ({b: s.b + 1}))` → `b === 3`. `unsubscribe_stops_notifications`.
  - `editor-core.test.ts` (`describe.skipIf(!built)` exactly like `runtimes/web/test/wasm.test.ts`; `EditorCore.create(readFileSync(wasmUrl))`):
    - `queries_and_undo_through_the_bridge`: `open(bounce)` → `tree()` is `{id: 1, type: 'Artboard', name: 'Main', children: [{id: 2, type: 'Shape', name: 'Box', children: []}]}`; `bounds([2])!.aabb` deep-equals `[50, 15, 100, 50]`; `apply([{op: 'set', id: 2, key: 'x', value: 110}])` → `[]`, `revision` +1, `bounds([2])!.aabb[0] === 60`; `undo() === true`.
    - `errors_carry_code_and_message`: `apply([{op: 'set', id: 99, key: 'x', value: 1}])` throws `EditorError` with `code === 'unknownId'`, `message === 'unknown object 99'`.
    - `draw_list_matches_the_golden`: `drawList(0)` bytes equal `fixtures/golden/bounce/t0000.bin`.
    - `subscribe_fires_on_document_change_only`: listener count 1 after an apply, still 1 after a query and after `begin()`; `open(bounce)` → count 2, `revision` and `generation` both increased.
    - `save_json_carries_the_block`: `saveJson({version: 1, selection: [2], view: {x: 1, y: 2, zoom: 3}})` contains `"editor": {"selection":[2],"version":1,"view":{"x":1,"y":2,"zoom":3}}`; `open` of that text → `editorBlock()` deep-equals the block.
- [ ] **Step 2:** `scripts/build-editor-wasm.sh && pnpm install && pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/editor test`, `pnpm --filter @vbie/editor exec tsc --noEmit`, `pnpm --filter @vbie/editor lint`, `pnpm --filter @vbie/editor build` → PASS; `pnpm -r test` → PASS; `pnpm --filter @vbie/editor dev` shows the four panels in the dark theme (check once in the in-app browser).
- [ ] **Step 5: Commit** `feat(editor): scaffold the editor app with core bridge and UI store` (+ Co-Authored-By line).

---

### Task 9: Viewport — camera, replay of the core draw list, Figma navigation

**Files:**
- Create: `runtimes/web/src/render/index.ts`, `editor/src/{viewport/camera.ts, viewport/render.ts, viewport/Viewport.tsx, tools/tool.ts, tools/hand.ts, app/shortcuts.ts}`, `editor/test/{camera.test.ts, render.test.ts, hand.test.ts, shortcuts.test.ts}`
- Modify: `runtimes/web/package.json` (`"exports": { ".": "./src/index.ts", "./render": "./src/render/index.ts" }`), `runtimes/web/AGENTS.md` (one line on `./render`), `editor/package.json` (`"@vbie/web": "workspace:*"`), `editor/src/app/App.tsx` (mount `Viewport`, tool buttons set `ui.tool`), `pnpm-lock.yaml`

**Interfaces:**
- Consumes: `EditorCore.{drawList, artboard, bounds, subscribe}` (Task 8); `Store`, `UiState`, `Camera` (Task 8).
- Produces `@vbie/web/render`: `export { decode, DecodeError } from './decode'; export type { Command } from './decode'; export { Replayer } from './replay'; export type { ReplayHost, Ctx2D } from './replay'; export { browserHost } from './host';`.
- Produces `camera.ts`: `MIN_ZOOM = 0.02`, `MAX_ZOOM = 256`; `toScreen(c, [x, y]): Pt2`, `toArtboard(c, [x, y]): Pt2`, `panBy(c, dx, dy): Camera`, `zoomAt(c, sx, sy, factor): Camera` (artboard point under (sx, sy) stays; zoom clamped), `wheelZoomFactor(deltaY): number` (Call 23), `wheel(c, e: { deltaX: number; deltaY: number; deltaMode: number; mod: boolean; x: number; y: number }): Camera`, `zoomToRect(rect: Rect, viewW, viewH, padding = 48): Camera`, `zoom100(c, viewW, viewH): Camera` (keeps the view center).
- Produces `render.ts`: `renderFrame(ctx, f: { width: number; height: number; dpr: number; camera: Camera; artboard: { width: number; height: number } | null; cmds: Command[]; replayer: Pick<Replayer, 'replay'>; overlay?: (ctx) => void }): void` — call order: `setTransform(1,0,0,1,0,0)`; `fillStyle = '#1e1e1e'`; `fillRect(0, 0, width·dpr, height·dpr)`; if artboard: `setTransform(dpr·zoom, 0, 0, dpr·zoom, dpr·x, dpr·y)`, `fillStyle = '#ffffff'`, `fillRect(0, 0, aw, ah)`, `save()`, `beginPath()`, `rect(0, 0, aw, ah)`, `clip()`, `replayer.replay(ctx, cmds)`, `restore()`; then `setTransform(dpr, 0, 0, dpr, 0, 0)` and `overlay?.(ctx)`.
- Produces `tools/tool.ts` (`PointerIn`, `KeyIn`, `Tool` — Contracts) and `tools/hand.ts`: `class HandTool implements Tool { constructor(ui: Store<UiState>) }` — drag pans the camera by the pointer delta; cursor `grab` / `grabbing`.
- Produces `shortcuts.ts`: `type Action = 'undo' | 'redo' | 'zoomFit' | 'zoom100' | 'zoomSelection' | 'toolSelect' | 'toolHand' | 'open' | 'save' | 'export'`; `shortcut(k: KeyIn): Action | null` — mod+`z` undo, mod+shift+`z` redo, shift+`Digit1` zoomFit, shift+`Digit0` zoom100, shift+`Digit2` zoomSelection, `v` toolSelect, `h` toolHand (no modifiers), mod+`o` open, mod+`s` save, mod+shift+`e` export; letters by `key.toLowerCase()`, digits by `code`. This task wires zoomFit/zoom100/zoomSelection/toolSelect/toolHand; Tasks 10/11 wire the rest.
- `Viewport.tsx` (`{ core, ui, tool }` where `tool: Tool | null` is the active non-hand tool, `null` until Task 10): canvas filling the center cell; size from `ResizeObserver`; one pending `requestAnimationFrame` render after a core change, camera or selection change, or image decode (`new Replayer(browserHost, requestRender)`); decode `core.drawList(0)` at once (`DecodeError` → `e.commands`); wheel listener `{ passive: false }` with `preventDefault`; Space held (keydown/keyup on window) or `ui.tool === 'hand'` routes pointer events to a `HandTool`, else to `tool`; pointer capture during a drag; `keydown` on window runs `shortcut()`, else `tool.key`; on first mount and whenever `core.generation` changes, zoom to fit the artboard.

- [ ] **Step 1: Write failing tests**
  - `camera.test.ts`: `toScreen({x: 10, y: 20, zoom: 2}, [5, 5])` → `[20, 30]` and `toArtboard` inverts it; `zoomAt({x: 0, y: 0, zoom: 1}, 100, 50, 2)` → `{x: -100, y: -50, zoom: 2}`; `zoom_clamps`: `zoomAt({…, zoom: 200}, 0, 0, 2).zoom === 256`, `zoomAt({…, zoom: 0.03}, 0, 0, 0.5).zoom === 0.02`; `wheelZoomFactor(50) === 0.5`, `(-50) === 2`, `(500) === 0.5`, `(0) === 1`; `wheel` without mod and `deltaX 3, deltaY 4` → camera moved by `(-3, -4)`, with `deltaMode 1` → `(-48, -64)`, with mod → `zoomAt` result; `zoomToRect([0, 0, 400, 400], 1000, 600)` → `{x: 248, y: 48, zoom: 1.26}`; `zoom100({x: 248, y: 48, zoom: 1.26}, 1000, 600)` → `{x: 300, y: 100, zoom: 1}` (within 1e-9).
  - `render.test.ts` (recorder fake context written in the test, a `{ replay: vi.fn() }` replayer): `render_clips_to_artboard_before_replay` asserts the exact call order above for `dpr 2, camera {x: 10, y: 20, zoom: 0.5}, artboard 200 × 100`; `render_without_artboard_paints_canvas_only` (Review Focus 2): no `replay`, no artboard fill, overlay still called.
  - `hand.test.ts` `hand_drag_pans`: `down(10, 10)`, `move(30, 15)` → camera `+20, +5`; `up` then `move` → no change.
  - `shortcuts.test.ts` `maps_figma_shortcuts`: a table of every row above, plus `v` with mod → `null`, `Digit1` without shift → `null`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm -r test`, `pnpm --filter @vbie/web exec tsc --noEmit`, `pnpm --filter @vbie/editor exec tsc --noEmit`, both `lint`s, `pnpm --filter @vbie/editor build`, `pnpm --filter web-gallery build` → PASS. In the in-app browser: the default artboard is white on `#1e1e1e`, fit to view; scroll pans, ⌘-scroll and pinch zoom at the cursor, Space-drag and H pan, ⇧1/⇧0 work.
- [ ] **Step 5: Commit** `feat(editor): add the viewport with Figma navigation` (+ Co-Authored-By line).

---

### Task 10: Select tool — select, marquee, move/resize/rotate drags, nudge, undo/redo

**Files:**
- Create: `editor/src/{tools/handles.ts, tools/select.ts, viewport/overlay.ts, app/selection.ts}`, `editor/test/{handles.test.ts, select.test.ts}`
- Modify: `editor/src/viewport/Viewport.tsx` (draw the tool overlay), `editor/src/app/App.tsx` (create the `SelectTool`, pass it when `ui.tool === 'select'`; wire `undo`/`redo` shortcuts)

**Interfaces:**
- Consumes: `EditorCore.{hitTest, inRect, bounds, apply, begin, commit, rollback, undo, redo, tree}`, `treeIds` (Task 8); `Tool`, `PointerIn`, `KeyIn`, camera helpers (Task 9).
- Produces `handles.ts` (artboard space, `Pt2` tuples, `Matrix` as `[a, b, c, d, tx, ty]`, `multiply(l, r)` = apply `r` then `l`):
  - `type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w'`; `type Box = [Pt2, Pt2, Pt2, Pt2]` (tl, tr, br, bl = `bounds.obb.corners`).
  - `handlePoints(box): Record<Handle, Pt2>` (corners and edge midpoints).
  - `pickHandle(box, p: Pt2, zoom): { kind: 'resize' | 'rotate'; handle: Handle } | null` — resize within `6 / zoom` of a handle point; rotate within `16 / zoom` of a corner and outside the box; else `null`.
  - `insideBox(box, p): boolean`.
  - `translate(dx, dy): Matrix`.
  - `resizeMatrix(box, handle, from: Pt2, to: Pt2, o: { proportional: boolean; fromCenter: boolean }): Matrix` — box frame `u = tr − tl`, `v = bl − tl` (a zero axis falls back to the other axis rotated 90°, or the unit axis); local `q = B⁻¹(to − tl)`, `f = B⁻¹(from − tl)`; anchor `a` = opposite handle in `[0, 1]²` (center with `fromCenter`); per affected axis `s = (q − a) / (f − a)` (1 when `f == a` or the axis is not affected); proportional: corners take the larger magnitude on both axes keeping each sign, edges give the other axis `|s|` about its center; `M = T(A)·B·S·B⁻¹·T(−A)`.
  - `rotateMatrix(box, from, to, snap: boolean): Matrix` — about the box center by the angle from `from` to `to`; with `snap` the box's resulting rotation (`atan2` of `tr − tl` plus the delta) rounds to a multiple of 15°.
- Produces `select.ts`: `class SelectTool implements Tool { constructor(core: Pick<EditorCore, 'hitTest' | 'inRect' | 'bounds' | 'apply' | 'begin' | 'commit' | 'rollback'>, ui: Store<UiState>); readonly marquee: Rect | null }` (screen rect). Pointer-down order: handle (resize/rotate) on the selection box, inside the selection box (move), `hitTest` at the pointer's artboard point with tolerance `4 / zoom` (click: `chain.at(-1)` top-level, mod: `chain[0]` leaf; shift toggles; a non-shift hit on an unselected item selects it; a hit drag moves the selection), else marquee (shift adds). A drag starts after 3 screen px; drags follow Call 13 with `matrix` = `translate(Δ/zoom)` / `resizeMatrix` (`shift` proportional, `alt` from center) / `rotateMatrix` (`shift` snap). `up` commits; `cancel` (Esc) rolls back. `key`: arrows nudge the selection by 1 (shift 10) artboard units via one `apply` (no transaction), Escape clears the selection when idle; returns false with no selection. `cursor`: `move` inside the box, `nwse-resize` nw/se, `nesw-resize` ne/sw, `ns-resize` n/s, `ew-resize` e/w, `grab` in a rotate zone, else `default`. `overlay`: selection box (1 px `#0d99ff`) with 8 white 7 × 7 px handles (1 px accent border) in screen space, the marquee as accent stroke + 10 % accent fill.
- Produces `app/selection.ts`: `pruneSelection(ui: Store<UiState>, core: Pick<EditorCore, 'tree'>): void` — keeps only selected ids in `treeIds(core.tree())`.
- App: `undo`/`redo` shortcuts call `core.undo()`/`core.redo()` (ignored while a drag is active), then `pruneSelection`.

- [ ] **Step 1: Write failing tests**
  - `handles.test.ts` (box `B0 = [[50,15],[150,15],[150,65],[50,65]]`, matrices within 1e-9):
    - `resize_corner_and_edge`: `resizeMatrix(B0, 'se', [150,65], [250,115], {})` → `[2,0,0,2,-50,-15]`; `'e'` `[150,40]→[200,40]` → `[1.5,0,0,1,-25,0]`.
    - `resize_proportional_and_from_center`: `'e'` proportional → `[1.5,0,0,1.5,-25,-20]`; `'se'` to `[250,65]` proportional → `[2,0,0,2,-50,-15]`; `'se'` from center to `[250,115]` → `[3,0,0,3,-200,-80]`.
    - `resize_past_the_anchor_flips` (Review Focus 1): `'e'` `[150,40]→[0,40]` → `[-0.5,0,0,1,75,0]`; `→[50,40]` → `[0,0,0,1,50,0]`.
    - `resize_in_a_rotated_box`: box `[[0,0],[0,100],[-50,100],[-50,0]]`, `'e'` `[-25,100]→[-25,200]` → `[1,0,0,2,0,0]`.
    - `rotate_and_snap`: `rotateMatrix(B0, [150,40], [100,90], false)` → `[0,1,-1,0,140,-60]`; to `[100 + 50·cos 20°, 40 + 50·sin 20°]` with snap → `a ≈ 0.965926`, `b ≈ 0.258819`.
    - `pick_handles`: zoom 1: `[50,15]` → resize nw; `[40,5]` → rotate nw; `[150,40]` → resize e; `[100,40]` → null; zoom 2: `[46,15]` → rotate nw (beyond 3, within 8), `[40,15]` → null.
  - `select.test.ts` (a fake core recording calls; camera `{x: 0, y: 0, zoom: 2}` unless noted):
    - `click_selects_top_level_mod_selects_leaf_shift_toggles`: hitTest → `[4, 3, 2]`: click → `[2]`; mod-click → `[4]`; selection `[2]` + shift-click on hit `[8]` → `[2, 8]`, again → `[2]`; click on `null` → `[]`.
    - `drag_moves_as_one_transaction`: hit `[2]` at (10, 10); moves to (20, 10), (30, 10); up → calls `begin, apply([{op: 'transform', ids: [2], matrix: [1,0,0,1,5,0]}]), rollback, begin, apply(… [1,0,0,1,10,0]), commit`.
    - `small_moves_are_clicks`: move 2 px then up → no `begin`.
    - `marquee_selects_by_area`: down on empty at (0, 0), move to (100, 60) → `inRect([0, 0, 50, 30])` and selection = its result; `marquee` is `[0, 0, 100, 60]` during the drag, `null` after up.
    - `escape_rolls_back_a_drag`: drag then `cancel()` → `rollback`, no `commit`.
    - `arrows_nudge`: selection `[2]`: `ArrowRight` → `apply([{op: 'transform', ids: [2], matrix: [1,0,0,1,1,0]}])` returns true; shift+`ArrowUp` → `[1,0,0,1,0,-10]`; no selection → returns false, no apply.
    - `undo_prunes_selection` (Review Focus 3): `pruneSelection(ui, core)` with selection `[2, 14]` and a fake `tree()` without 14 → `[2]`; with `tree()` `null` → `[]`.
- [ ] **Step 2:** `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/editor test`, `tsc --noEmit`, `lint`, `build` → PASS. In the in-app browser with `fixtures/groups.vbie.json` loaded through the dev console (`core.open`) or Task 11's Open: click, ⌘-click, ⇧-click, marquee, drag-move, handle resize with ⇧/⌥, rotate with ⇧, arrows, ⌘Z/⇧⌘Z each behave as Figma.
- [ ] **Step 5: Commit** `feat(editor): add the select tool with move, resize, rotate and undo` (+ Co-Authored-By line).

---

### Task 11: Layers and design panels; open, save, export

**Files:**
- Create: `editor/src/{panels/LayersPanel.tsx, panels/DesignPanel.tsx, panels/design.ts, io/files.ts, io/view.ts, app/Toolbar.tsx}`, `editor/test/{layers.test.tsx, design.test.ts, files.test.ts, view.test.ts}`
- Modify: `editor/src/app/App.tsx` (panels, toolbar, `open`/`save`/`export` shortcuts), `editor/package.json` (devDependencies `jsdom`, `@testing-library/react`), `editor/AGENTS.md` (panels and io lines), `pnpm-lock.yaml`

**Interfaces:**
- Consumes: `EditorCore.{tree, bounds, open, reset, saveJson, exportBinary, editorBlock, subscribe}`, `treeIds` (Task 8); camera `zoomToRect` (Task 9); `shortcut` actions `open`/`save`/`export` (Task 9).
- Produces `LayersPanel({ tree, selection, onSelect }: { tree: TreeNode | null; selection: number[]; onSelect(ids: number[]): void })`: the artboard row, then its subtree with each level's children in reverse file order (top first), indented 12 px per depth, fully expanded; a row click → `onSelect([id])`, shift- or mod-click toggles the id; selected rows use `--accent` background. Rows are `<div role="treeitem" aria-selected>` with the node name (type when the name is empty).
- Produces `design.ts`: `designFields(b: Bounds | null): { x: string; y: string; w: string; h: string; rotation: string }` — `x, y = obb.corners[0]`, `w, h = obb.width/height`, `rotation = −obb.rotation·180/π` (Call 24); `fmt(v) = String(Number(v.toFixed(2)))` with `-0` → `'0'`; `null` → all `''`. `DesignPanel({ bounds })` shows X, Y, W, H, ⟳ as read-only fields (`<input readOnly>`).
- Produces `io/files.ts`:
  ```ts
  export interface FileEnv {
    showOpenFilePicker?: (o?: object) => Promise<FileSystemFileHandle[]>;
    showSaveFilePicker?: (o?: object) => Promise<FileSystemFileHandle>;
    pickFile(): Promise<File | null>;               // <input type=file accept=".vbie,.json">
    download(blob: Blob, name: string): void;       // <a download>
  }
  export const browserEnv: FileEnv;
  export interface OpenedFile { name: string; bytes: Uint8Array; handle?: FileSystemFileHandle }
  export function openFile(env?: FileEnv): Promise<OpenedFile | null>;     // picker or input; AbortError → null
  export function saveFile(data: BlobPart, name: string, handle: FileSystemFileHandle | undefined, env?: FileEnv): Promise<FileSystemFileHandle | undefined>;
  export function saveName(fileName: string): string;    // 'Untitled' → 'Untitled.vbie.json', 'a.vbie' → 'a.vbie.json', 'a.vbie.json' → same
  export function exportName(fileName: string): string;  // 'a.vbie.json' → 'a.vbie', 'Untitled' → 'Untitled.vbie'
  export function displayName(fileName: string): string; // 'a.vbie.json' → 'a', 'a.vbie' → 'a'
  ```
  `saveFile`: existing handle → `createWritable`, `write(data)`, `close()`; else `showSaveFilePicker({ suggestedName: name })` when present; else `download`. The picker types are declared in `files.ts` (not in lib.dom).
- Produces `io/view.ts`: `restoreView(block: unknown, ids: Set<number>): { selection: number[]; camera: Camera } | null` — only `version === 1` with finite `view.x`, `view.y` and `view.zoom > 0`; selection filtered to `ids`.
- App: toolbar shows Open, Save, Export buttons, the `displayName`, and `ui.status`. Open → `core.open(bytes)` (an `EditorError` goes to `ui.status`, document untouched) → `restoreView(core.editorBlock(), treeIds(core.tree()))` or zoom-to-fit with an empty selection; the save handle is kept for the next ⌘S. Save → `core.saveJson({ version: 1, selection, view: camera })` to `saveName`; Export → `core.exportBinary()` to `exportName`.

- [ ] **Step 1: Write failing tests**
  - `layers.test.tsx` (`// @vitest-environment jsdom`, RTL): tree root `{id 1, type 'Artboard', name 'Groups'}` with children `[2 'Outer', 8 'Layered' (children 9 'Red', 13 'Green')]` → rows read `Groups, Layered, Green, Red, Outer`; click `Layered` → `onSelect([8])`; selection `[2]` + shift-click `Layered` → `onSelect([2, 8])`; mod-click `Outer` with selection `[2]` → `onSelect([])`; row 2 has `aria-selected="true"`.
  - `design.test.ts`: bounce bounds → `{x: '50', y: '15', w: '100', h: '50', rotation: '0'}`; obb `{corners: [[10.004, 20], …], width: 30.125, height: 30, rotation: Math.PI / 2}` → `x '10', w '30.13', rotation '-90'`; `null` → all `''`.
  - `files.test.ts`: the name tables above; `saveFile_writes_through_an_existing_handle` (fake handle records `write(data)`, `close()`, no picker call); `saveFile_uses_the_picker_then_download` (env with `showSaveFilePicker` → its handle written and returned; env without → `download(blob, name)` called, returns `undefined`); `openFile_reads_picker_or_input` (picker handle's `getFile()` → `{name, bytes, handle}`; env without picker → `pickFile`; picker rejecting with `DOMException('', 'AbortError')` → `null`).
  - `view.test.ts`: `restore_ignores_unknown_editor_block` (Review Focus 4): `null`, `5`, `{version: 2, …}`, `{version: 1, view: {x: 0, y: 0, zoom: 0}}` → `null`; `open_restores_or_clears_selection` (Review Focus 3): `{version: 1, selection: [2, 99], view: {x: 1, y: 2, zoom: 3}}` with ids `{1, 2}` → `{selection: [2], camera: {x: 1, y: 2, zoom: 3}}`.
- [ ] **Step 2:** `pnpm install && pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** the files above.
- [ ] **Step 4: Verify** `pnpm -r test`, `pnpm --filter @vbie/editor exec tsc --noEmit`, `lint`, `build` → PASS; `cargo test --workspace` → PASS; goldens untouched. Manual walkthrough in the in-app browser, one screenshot each into `docs/progress/assets/p2a-<step>.png` for the controller: open `fixtures/groups.vbie.json`; select from canvas and from the layers panel (both stay in sync); move, resize, rotate, undo, redo; the design panel follows; save as `groups.vbie.json` and reopen (selection and view restored); export `.vbie` and play it in `pnpm --filter web-gallery dev` (drop it into `fixtures/` only for the check, then delete it).
- [ ] **Step 5: Commit** `feat(editor): add layers and design panels and file open, save, export` (+ Co-Authored-By line).
