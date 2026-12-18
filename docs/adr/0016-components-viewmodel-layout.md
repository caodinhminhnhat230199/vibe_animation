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
