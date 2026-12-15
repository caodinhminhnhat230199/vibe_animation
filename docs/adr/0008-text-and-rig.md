# ADR-0008: Text and Rig (P4a Text, P4b Bones & Skin, P4c Constraints & IK)

- Status: Accepted (P4a, P4b, P4c)
- Date: 2026-12-15
- Scope: Phase 4 Part A (Text engine and format `1.2`), Part B (Bone hierarchy, PointsPath skinning and format `1.3`), and Part C (Topological constraints, IK solver and format `1.4`).

## P4a — Text

### Context

Every `.vbie` runtime renders frames by replaying a platform-neutral binary draw list (`vbie_draw`) emitted by the Rust core (`vbie-runtime`). Relying on OS text APIs (Canvas2D `fillText`, Flutter `ParagraphBuilder`, CoreText) would break pixel determinism across Linux/macOS/Web/iOS/Android because line breaking, kerning, diacritic positioning, and font fallback differ per OS.

We also needed embedded fonts (so exported files stay self-contained), multi-run styled rich text inside one `Text` box, animated text layout/run properties, runtime text replacement (`setText` / `getText`), and safe failure when an older runtime (`1.0`/`1.1`) opens a file containing Text.

### Decisions

1. **Format `1.2`, non-skippable `text` group (`[500, 599]`)**:
   - Added non-skippable `text` group (`since: "1.2"`, `skippable: false`) in `spec/registry.json` (`FORMAT_MINOR = 2`, codegen regenerated Rust/TS/Dart schemas). Using any `FontAsset` (`500`), `Text` (`501`), or `TextRun` (`502`) raises `minRuntime` to `"1.2"`; older CLIs/runtimes (`1.0`/`1.1`) reject those files cleanly with `UnsupportedVersion` instead of silently dropping text.
   - Enums: `TextAlign` (`left`, `center`, `right`), `TextWrap` (`noWrap`, `wrap`), `TextOverflow` (`visible`, `clip`).
   - Properties `500–507`: `align`, `wrap`, `overflow`, `lineHeight`, `letterSpacing` on `Text`; `text`, `fontId`, `fontSize` on `TextRun`. Shared props (`name`, `x`, `y`, `rotation`, `scaleX`, `scaleY`, `opacity`, `originX`, `originY`, `blendMode`) and animatable `objectId` targets include `Text` / `TextRun`, and `Listener`/`StateTransition` `targetId` accepts `Text`.

2. **Pure-safe-Rust shaping & outline pipeline (`vbie-runtime/src/text/`)**:
   - Pinned `rustybuzz = "=0.20.1"` and `ttf-parser = "=0.25.1"` (no `unsafe`, no C HarfBuzz FFI) under `#![forbid(unsafe_code)]`.
   - `Text` transforms glyph outlines from font Y-up units into artboard Y-down space using `fontSize / upem` scale and `baseline = ascent * scale`, keeping exact cross-platform glyph outlines emitted via standard draw-list `DefinePath` / `UpdatePath` / `DrawPath` / `FreePath` opcodes (no new draw-list opcode needed).
   - Shaping & outline safety budgets (`vbie-runtime/src/text/mod.rs`): `MAX_FONTS = 32`, `MAX_FONT_BYTES = 4 MiB`, `MAX_TEXT_RUNS = 1024`, `MAX_TEXT_BYTES = 16 KiB`, `MAX_GLYPHS_PER_TEXT = 4096`, and `MAX_OUTLINE_VERBS = 65_536` protect against hostile `.ttf`/`.otf` fonts and runaway text payloads without panics.
   - Combining marks keep the same cluster as their base glyph when applying `letterSpacing` so Vietnamese and multi-mark diacritics stay anchored over their base characters.

3. **Scene caching, clipping, hit-testing, and animation (`vbie-runtime`)**:
   - `TextCache` builds run paths once per static `Text` node (`DefinePath`) and only re-shapes/emits `UpdatePath` on frames where animated layout/run properties or runtime `set_text` overrides mark the node dirty (`needs_layout` / `dynamic`).
   - `Text` with `overflow: "clip"` emits `ClipPath` (resolved to `[bw, bh]`) with an empty-clip guard (`width <= 0 || height <= 0`) so zero-area boxes never trap clipped content.
   - Hit testing (`vbie_runtime::hit`) includes `Text` bounding boxes so state-machine `Listener` targets work identically on `Text`, `Shape`, `Group`, and `Image`.

4. **Cross-platform runtime APIs (`set_text` / `get_text`)**:
   - Rust `Instance::{set_text, get_text, text_runs}` tracks runtime overrides keyed by `run_name` (updating every `TextRun` with matching `name` and returning the first match) and restores base text cleanly on `reset()`.
   - Exposed uniformly across C ABI (`vbie-ffi`: `vbie_set_text`, `vbie_get_text` wrapped in `catch_unwind`, regenerated `include/vbie.h`, keep-alive table in `vbie_flutter.c` at 19 exported symbols), WASM (`vbie-wasm`), Web (`@vbie/web`), React (`@vbie/react` pre-load queue + `useVbie` + `VbieHandle`), and Flutter (`vbie_flutter` `NativeInstance` + `VbieController` pre-load queue + paused-view repaint trigger).

5. **Editor integration (`vbie-editor-core` + `@vbie/editor`)**:
   - Added `Command::AddFont`, `Command::AddText`, `Query::Fonts`, `Query::Text`, root `FontAsset` summary counts (`summary.rs`), `size::expand` resizing (`width`/`height` with auto-sized AABB fallback when `<= 0`), `transform`/`ungroup`/`delete`/keyframe support, and `@vbie/editor` bindings.
   - Bundled Apache-2.0 `Roboto-Regular.ttf` (`171,676` bytes) in `editor/src/assets/`, added `TextTool` (`T`, auto-sized click or fixed-box drag, single embedded Roboto asset reused across nodes), and `TextSection` inside `DesignPanel` (layout controls, run text live preview, `.ttf`/`.otf` font import with a `16 MB` pre-read guard in UI and `MAX_FONT_BYTES = 4 MiB` enforced in `vbie-editor-core` / `vbie-runtime` with atomic rollback, `+ Run`/`- Run`, and Animate ◆ keyframe toggles).

### Measurements & Conformance

- **Binary size impact** (measured in release mode on macOS arm64 / `wasm32-unknown-unknown` vs P3c baseline):
  - `vbie_wasm_bg.wasm`: `1,278,829 B` raw / `429,060 B` (`gzip -9`) — well within spec §20 target after `rustybuzz` + `ttf-parser`.
  - `libvbie_ffi.dylib`: `1,769,168 B` raw.
- **Canonical fixture & goldens**: `fixtures/text.vbie.json` (`29` objects, format `1.2`, multi-run Vietnamese + ASCII wrapping, alignment, overflow clip, animated `fontSize` / `color` / `letterSpacing`) contributes `16` draw-list golden files (`8 .bin` + `8 .txt` across `t{0000,0250,0500,1000}` and `s{0000,0250,0500,1000}`) and `4` reference PNGs (`t0000`..`t1000`), bringing the full 14-fixture conformance suite to `112` `.bin` draw lists (`224` `.bin`/`.txt` files) and `56` reference PNGs (`vbie-raster`).
- **3-runtime conformance**: Web (`@napi-rs/canvas`) and Flutter (`dart:ui`) match `vbie-raster` image goldens under a `fixtures/golden-img/overrides.json` threshold of `36‰` (`maxBeyondPermille: 36` on `text`, observed worst Web `t0000`: `31.68‰` from dense small-text subpixel anti-aliasing differences across rasterizers). Pre-P3 `1.0` CLI forward-compatibility check confirms `fixtures/text.vbie.json` is rejected (`UnsupportedVersion`).

## P4b — Bones & Skin

### Context

Characters need a hierarchy of animated bones and shapes that bend with them. Platform-specific deformation would break the draw-list parity from P1–P4a. The format must also make rigged files fail clearly on runtimes that do not understand skinning.

### Decisions

1. **Format `1.3`, non-skippable `rig` group (`600–699`).** `Bone` (`600`) can be a child of an Artboard, Group or Bone; Shape, Group, Image and Text may be children of a Bone. `Skin` (`601`) belongs to a `PointsPath`, `SkinBone` (`602`) to a Skin, and `VertexWeight` (`603`) to a Vertex. Properties `600–608` store `boneLength`, the six bind-matrix components, `boneId` and `weight`. `boneLength` is separate from `DashSegment.length`. A file with rig content writes `minRuntime: 1.3`; older runtimes reject it with `UnsupportedVersion`. Existing `1.0–1.2` files keep their headers and goldens.
2. **Core-only linear blend skinning.** The runtime builds the node hierarchy before resolving each Skin's bones. In shape-local space it applies the weighted transform `S_current⁻¹ · B_current · B_bind⁻¹ · S_bind` to each vertex. Cubic tangent offsets use the matrix's linear part. Matrix composition and weight normalization use `f64`, with one final cast to `f32`; non-finite/singular matrices or missing positive influences leave the affected vertex unchanged. A Skin uses at most 64 bones and a vertex at most four active weights. Bone and ancestor transform slots and weight slots dirty the path cache, so a changed pose emits `UPDATE_PATH`.
3. **Reuse the draw-list path opcodes.** Deformed `PointsPath` outlines use `DEFINE_PATH`/`UPDATE_PATH`/`DRAW_PATH`; no platform replayer implements skinning. Opcode `0x13 VERTICES` remains reserved for future triangle/image meshes, which P4b does not provide. This replaces the provisional P4 design's triangle-mesh scope and avoids a new replay contract for outline deformation.
4. **Editor commands and queries.** `AddBone`, `BindSkin` and `SetVertexWeights` run in `vbie-editor-core`, validate limits, and participate in exact undo/redo. `BindSkin` stores bind matrices and initializes each vertex from its two nearest bones; rebinding replaces prior Skin/weights atomically. `SetVertexWeights` rejects a vertex without a Skin and bone IDs outside that Skin's binding, because the runtime would silently ignore those weights. Deleting a `Skin` cascades sibling `VertexWeight` objects (and any keyframes targeting them) in one bulk `RemovePositions` undo step. `Query::Rig` reports the posed bone start/tip and full world matrix, plus Skin bones and vertex weights. `BoneTool` (`B`) creates and chains bones using that matrix, including unequal or mirrored parent scale. `RigSection` selects a PointsPath, binds/unbinds bones, edits up to four weights per vertex, and exposes Bone length with an Animate keyframe toggle. Its bone picker caps selection at 64.

### Verification and limits

- `fixtures/rig-skin.vbie.json` (66 objects, four-bone chain, cubic skinned limb and animated bend) adds eight fresh/sequential draw-list pairs and four reference PNGs, for 15 fixture/artboard directories and 60 image goldens. Rust/WASM/Web and Flutter FFI draw lists match byte-for-byte; the Web and Flutter image checks use the measured `7‰` edge anti-aliasing override in `fixtures/golden-img/overrides.json`, with a negative test that removes the gradient fill. The pre-P3 `1.0` CLI rejects the file as format `1.3`.
- The editor walkthrough drew two Bones and a four-vertex path, bound Skin, added two Bone-length keyframes, and exported a 26-object `.vbie`; `vbie-cli validate` accepted format `1.3`. The Web gallery displayed `rig-skin.vbie.json`. Rebuilt `VbieFFI.xcframework` ran the same fixture on an iPhone 12 Pro Simulator with Metal/Impeller. Screenshots and test counts are in `docs/progress/2026-12-15-p4-progress.html`. Simulator screenshots are visual checks, not real-device performance measurements.
- Triangle/image meshes (`VERTICES`), brush-based weight painting, and direct post-creation Bone handles are deferred. Basic numeric weight editing and Bone creation drag are available now; see `docs/BACKLOG.md`.

## P4c — Constraints & IK

### Context

With `Bone` hierarchies and `Skin` vertex weights in place (`P4b`), rigs still required keyframing every bone rotation by hand. Designers need inverse kinematics (2-bone limbs and longer N-bone chains) plus spatial and curve constraints (`Transform`, `Rotation`, `Scale`, `Distance`, `FollowPath`) that compose deterministically inside `vbie-runtime`, never diverge across Web/Flutter/Rust, reject invalid files cleanly on pre-P3 runtimes, and expose full authoring and animation keyframing in `@vbie/editor`.

### Decisions

1. **Format `1.4`, extending non-skippable `rig` (`600–699`).** Added enum `DistanceMode` (`limit`, `min`, `max`), six constraint node types (`IKConstraint` `604` under `Bone`; `TransformConstraint` `605`, `RotationConstraint` `606`, `ScaleConstraint` `607`, `DistanceConstraint` `608`, and `FollowPathConstraint` `609` under any scene node `Group`/`Bone`/`Shape`/`Image`/`Text`), properties `609–621` (`constraintTargetId` `609` as its own `id` property rather than reusing skippable `400 targetId`, `strength`, `chainCount`, `invertDirection`, `copyX`, `copyY`, `copyRotation`, `copyScale`, `offsetAngle`, `distance`, `distanceMode`, `pathOffset`, `orient`), and widened `302 objectId` (`KeyedProperty`) targets so constraints can be keyframed. Using any `1.4` feature raises `minRuntime` to `1.4`, so pre-P3 runtimes reject it with `UnsupportedVersion`. Existing `1.0–1.3` headers and goldens stay unchanged.
2. **Core topological constraint graph (`vbie-runtime/src/build/constraints.rs`).** At scene build time, constraints are ordered with Kahn's topological sort using `Reverse(file_index)` tie-breaking (preserving authoring order among independent constraints while guaranteeing target-before-parent evaluation) and deterministic file-order fallback when cyclic dependencies exist. Hard caps (`MAX_CONSTRAINTS = 256`, `MAX_IK_CHAIN = 16`) bound hostile inputs.
3. **Pure-Rust `f64` IK and spatial solver (`geom/constraints/`).**
   - `Instance` evaluates unskinned transforms -> topological constraint solve (`solve_constraints`, using parent world matrices and ancestor-before-child updates) -> LBS skinning and path/text emission when `has_constraints` is true (`PathCache` runs a matching two-phase pass), so IK/spatial results deform skinned `PointsPath`s, update `NodeView` for `hit::node_hit`, and feed `emit` identically on every runtime.
   - `ik.rs` implements 1-bone aim, analytical 2-bone law-of-cosines IK with `invertDirection` bend flip, and N-bone FABRIK (with fixed collinear-arch breaking and `MAX_FABRIK_ITERS = 32` iterations over chains capped at `MAX_IK_CHAIN = 16`) in `f64`.
   - `spatial.rs` implements `Transform`, `Rotation`, `Scale`, `Distance` (`limit`/`min`/`max`), and `FollowPath` (sampling curve arclength & tangent via `geom/measure.rs::sample_point_and_tangent` across `Rect`/`Ellipse`/`Polygon`/`Star`/`PointsPath`), blending by animatable `strength` in `0..=1`.
4. **Editor commands, validation & UI (`vbie-editor-core` + `@vbie/editor`).**
   - `Command::AddConstraint` validates parent/target artboard membership, `Bone` parent for IK, self/IK-chain target exclusion, `Shape`-with-geometry requirement for `FollowPath`, finite floats, `strength` `0..=1`, `chainCount` `1..=16`, and `distance >= 0`. Both `Command::Set` and `Command::Unset` on `chainCount` (and `Set` on `constraintTargetId`) re-validate IK target exclusion so the editor never leaves a state the runtime silently disables. `Query::Rig` includes all active constraints with posed values and world `parentPos`/`targetPos`.
   - `ConstraintsSection.tsx` (with helper `constraints.ts`) renders in `DesignPanel` for any single selected node, gates `IK` to `Bone`s and targets per constraint rule, converts `offsetAngle` between degrees (UI) and radians (core), exposes Animate ◆ toggles (`strength`, `offsetAngle`, `distance`, `pathOffset`), and blurs `<select>` controls after selection. `overlay.ts` / `Viewport.tsx` draws a `[4, 4]` dashed target link and crosshair marker outside Preview (`rigDirty` ensures Preview exit refreshes overlays cleanly).

### Verification and limits

- `fixtures/rig-ik.vbie.json` (`format 1.4`, 94 objects exercising 2-bone IK + `FollowPath` + `Skin`, 3-bone FABRIK, `Distance`, `Rotation`, `Transform`, and `Scale`) adds its own golden set, expanding the suite to 16 fixture/artboard directories and 64 image goldens (128 draw lists). Rust/WASM/Web and Flutter FFI draw lists are byte-identical; Web and Flutter image conformance pass under the measured `6‰` `maxBeyondPermille` override for `rig-ik` in `fixtures/golden-img/overrides.json` (with negative `fillLinear` checks). The pre-P3 `1.0` CLI rejects `rig-ik.vbie.json` as `UnsupportedVersion` `1.4`.
- Chrome CDP walkthrough (`p4c-editor-ik.png`) authored a two-bone IK rig targeting an `Ellipse`, keyed `strength` in Animate mode, and exported 11 objects validated as `format 1.4` by `vbie-cli validate`. `web-gallery` (`p4c-gallery-web.png`, ~60.8 fps) and rebuilt `VbieFFI.xcframework` on iPhone 12 Pro Simulator Metal/Impeller (`p4c-gallery-flutter.png`, 60 fps, build p90 2.2 ms, raster p90 1.0 ms) rendered `rig-ik.vbie.json` identically.
- Release binary footprint at completion of P4 (`scripts/build-wasm.sh` & `cargo build --release -p vbie-ffi`):
  - `runtimes/web/src/wasm/vbie_wasm_bg.wasm`: `1,324,973 B` raw (`448,892 B` `gzip -9`)
  - `core/target/release/libvbie_ffi.dylib`: `1,827,088 B` raw
- Deferred limits recorded in `docs/BACKLOG.md`: pole targets for 2-bone/chain IK twist control, visual viewport drag handles for distance/path-offset/aim offsets (edits go through numeric fields/targets), and cyclic constraint diagnostic warnings in `vbie validate`.
