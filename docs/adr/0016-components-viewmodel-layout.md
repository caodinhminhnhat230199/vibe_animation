# ADR-0016: Format 1.8 Components, ViewModels & Auto Layout

- **Status:** Accepted
- **Date:** 2026-12-18
- **Tracking:** `docs/ENHANCEMENTS.md` (`E-21`, `E-22`; `T-27`, `T-28`, `T-29`)

## 1. Reusable Components & ViewModel Data Binding (`T-27`, `T-28`)

Format `1.8` un-reserves property/type range `[800, 899]` (`"data"`, `since: "1.8"`, non-skippable) so runtimes older than `1.8` reject documents that rely on nested component instancing or ViewModel data binding (`minRuntime: 1.8`).

### Schema Additions
- **`800 ComponentInstance`** (parents: `Artboard`, `Group`, `Bone`): places a reusable child instance of another `Artboard` (`artboardId`, optional `stateMachineName`, optional `viewModelId`, transform + `opacity`).
- **`801 ViewModel`** (root): named container of typed observable properties (`ViewModelProperty` children). Both `Artboard` and `ComponentInstance` may reference a `viewModelId`.
- **`802 ViewModelProperty`** (parent: `ViewModel`): typed datum with `vmKind` (`ViewModelKind`: `number`, `boolean`, `string`, `color`, `trigger`, `enumKind`) and typed defaults (`numberValue`, `boolDefault`, `stringValue`, `colorDefault`, `enumValues`).
- **`803 PropertyBinding`** (parents: scene nodes, `TextRun`, `SolidColor`, `Rect`, `Ellipse`, `ComponentInstance`): binds `vmPropertyId` to `targetProperty` (`"x"`, `"y"`, `"rotation"`, `"scaleX"`, `"scaleY"`, `"opacity"`, `"width"`, `"height"`, `"color"`, `"text"`, or `"input:<smInput>"`) with `bindingDir` (`vmToTarget`, `targetToVm`, `twoWay`).
- **`804 ViewModelOverride`** (parent: `ComponentInstance`): per-instance override values for any `ViewModelProperty` of that component's `ViewModel`.

### Runtime & Safety Guarantees
- **Acyclic Instancing & Budgets:** File loading / instance construction rejects component reference cycles (`RuntimeError::ComponentCycle`), bounds nesting depth to `16`, and caps total instantiated component instances per root `Instance` at `256`.
- **Disjoint Draw-List IDs:** Every child component instance allocates its `PathCache` and `TextCache` `path_id`s with a monotonic non-overlapping `path_id_offset`, preventing `DefinePath` / fill / stroke / clip collisions in downstream renderers without changing the binary draw list wire format.
- **ViewModel Sync & Forwarding:** Bindings synchronize during `Instance::new`, `advance`, `vm_set_*`, `reset`, and bidirectional (`twoWay` / `targetToVm`) SM input updates. Pointer events transform into child component local artboard coordinates; keyboard events propagate down; child events bubble to the parent queue up to `MAX_EVENTS`.
- **Cross-Runtime Parity:** Exposed identically via Rust `Instance::vm_*`, 10 `vbie_vm_*` FFI functions (`catch_unwind`), `vbie-wasm`, `@vbie/web` `VbieViewModel`, `@vbie/react`, `vbie_flutter` `VbieViewModel`, and `vbie-editor-core` + Editor UI panels.

## 2. Deterministic Flexbox Auto Layout (`T-29`)

Format `1.8` also un-reserves property/type range `[700, 799]` (`"layout"`, `since: "1.8"`, non-skippable) to provide a single cross-platform Flexbox layout pass inside `vbie-runtime`.

### Schema Additions
- **`700 LayoutContainer`** (parents: `Artboard`, `Group`, `Shape`): enables Flexbox container arrangement for its parent's direct scene children with `direction` (`row` / `column`), `gap`, `padTop/padRight/padBottom/padLeft`, `alignItems` (`start` / `center` / `end` / `stretch`), `justifyContent` (`start` / `center` / `end` / `spaceBetween` / `spaceAround` / `spaceEvenly`), and `layoutWrap` (`bool`).
- **`701 LayoutSizing`** (parents: `Group`, `Shape`, `Image`, `Text`, `ComponentInstance`): configures child box sizing with `widthMode` / `heightMode` (`LayoutSizingMode`: `fixed`, `hug`, `fill`), `minWidth` / `maxWidth` / `minHeight` / `maxHeight` (`<= 0` = unbounded), `flexGrow`, and `alignSelf` (`LayoutAlignSelf`: `auto`, `start`, `center`, `end`, `stretch`).

### Two-Pass `f64` Solver & Anchor Normalization
- **Bottom-Up Intrinsic Pass:** Measures leaf intrinsic boxes (`Rect` / `Ellipse` / `Polygon` / `Star` bounds, `Image` size, `Text` content bounds via `TextCache::box_size`, `ComponentInstance` target artboard size) and `hug` containers recursively in `f64`.
- **Top-Down Arrangement Pass:** Resolves available main/cross space after padding, wraps flex lines when `layoutWrap` is true, distributes remaining positive space proportionally across `fill` (`widthMode == fill` / `heightMode == fill`) and `flexGrow > 0` items respecting `min`/`max` bounds, positions items per `justifyContent` and `alignItems`/`alignSelf`, stretches cross size when aligned to `stretch`, and updates target `floats` (`x`, `y`, `width`, `height`) deterministically.
- **Coordinate System Contract:** Centered primitive shapes (`Rect`, `Ellipse`, `Polygon`, `Star`) and `Image` nodes position their node origin `(x, y)` at box center `(box_x + box_w / 2, box_y + box_h / 2)`, whereas `Artboard`, `Group`, `Text`, and `ComponentInstance` use top-left `(box_x, box_y)`. When a flex parent `Shape` owns a `Rect` child background, a `hug` / `stretch` solve resizes that background shape to match the container bounds before path regeneration and constraints run.
- **Reflow Triggers:** Runs automatically inside `Instance` initialization, animation / SM frame evaluation, `set_text()`, `vm_set_*()`, `seek()`, and `reset()`.
- **Editor property updates:** The incremental preview rebuilds the instance for artboards with auto layout so edits to layout inputs recompute child boxes at the base pose. The slot-only update path applies to artboards where the derived layout pass is unnecessary.


### Responsive viewport fit

- The opt-in runtime fit mode is `Fit::Layout` in Rust, `layout` in Web and React, and `VbieFit.layout` in Flutter. FFI and WASM use fit value `3`.
- An artboard with a root `LayoutContainer` keeps its authored logical height. The logical width follows the viewport aspect ratio. A narrow viewport can wrap flex items without stretching geometry, and proportional changes to the backing resolution keep layout coordinates stable. The artboard-to-view transform uses uniform scale and pointer hits use the reflowed artboard bounds.
- Contain, Cover and Fill keep the authored dimensions. Layout fit falls back to Contain on artboards without an artboard-level layout container. Returning to one of the fixed fits restores the authored layout dimensions. Invalid view dimensions produce no draw commands and keep the previous layout.
- A layout container under an ordinary scene node forms an independent layout subtree. It lays out its own children at its intrinsic size and keeps its authored transform.
