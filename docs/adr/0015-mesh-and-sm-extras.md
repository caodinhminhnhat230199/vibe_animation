# ADR-0015: Format `1.7` Skinned Mesh Deformation (`0x14 VERTICES`), IK Pole Targets & State Machine Extras

- **Status:** Accepted
- **Date:** 2026-12-18
- **Scope:** `spec/registry.json` (`1.7`), `vbie-draw`, `vbie-runtime`, `vbie-raster`, `@vbie/web`, `vbie_flutter`, `vbie-editor-core`, `@vbie/editor`

## §1 Skinned Mesh & IK Pole Targets

### Registry (`rig` 600–699, non-skippable `since: "1.7"`)
- Added object types:
  - `610 Mesh` (children of `Shape` or `Image`): triangle mesh surface overriding rigid primitive bounds/path emission.
  - `611 MeshVertex` (child of `Mesh`): owns `x`, `y` rest coordinates, normalized texture coordinates `u`, `v`, and optional `VertexWeight` children (`603 VertexWeight` extended to parent `MeshVertex`).
  - `612 MeshTriangle` (child of `Mesh`): owns `i0`, `i1`, `i2` triangle vertex indices.
- Extended `601 Skin` (`parents: ["PointsPath", "Mesh"]`) so Linear Blend Skinning (`f64` accumulate -> single `f32` cast) deforms `MeshVertex` positions identically to path vertices.
- Added `622 poleTargetId` (`kind: id`, optional on `604 IKConstraint`) pointing to a scene node (`Group | Bone | Shape | Image | Text`). When present and non-collinear with the IK root-to-target segment, the 2-bone analytical solver selects the elbow/knee bend sign whose midpoint aligns with the pole vector relative to the chord midpoint; otherwise falls back to `invertDirection`.

### Draw List Opcode `0x14 OP_VERTICES`
- Wire layout (little-endian, no padding):
  - `0x14` (`u8` opcode)
  - `image_id: u32` (`0` = vector fill paint, `> 0` = `ImageAsset` texture)
  - `vertex_count: u16` (`<= 4096` `MAX_MESH_VERTICES`)
  - `vertices`: `vertex_count * [x: f32, y: f32, u: f32, v: f32]`
  - `index_count: u32` (multiple of `3`, `<= 8192 * 3` `MAX_MESH_TRIANGLES * 3`)
  - `indices`: `index_count * u16`
  - `paint`: encoded `Paint` (Solid / Linear / Radial)
- Hard hostile-input caps enforced during encoding, decoding, and rasterization across Rust, Web, and Flutter.

## §2 State Machine Extras (v1.7b)

### Registry (`interaction` `400..499`, `since: "1.7"`)
- Added object types (`423..425`):
  - `423 BlendState2D` (parent `StateMachineLayer`, children `BlendAnimation2D`, `StateTransition`, `StateEvent`): owns `xInputId` (`NumberInput`), `yInputId` (`NumberInput`).
  - `424 BlendAnimation2D` (parent `BlendState2D`): owns `animationId`, `posX`, `posY`.
  - `425 KeyboardListener` (parent `StateMachine`, children `ListenerBoolChange` / `ListenerNumberChange` / `ListenerTriggerChange` / `ListenerFireEvent`): owns `keyCode` (`string`) and `keyEvent` (`KeyEventKind`: `down` / `up`). Existing `ListenerEvent` enum values (`down`, `up`, `enter`, `exit`, `move`) stay at `since: "1.1"` so pre-1.7 state machine files keep `minRuntime = 1.0`.
- Added enum `LayerBlendMode` (`replace = 0`, `additive = 1`, property `412 layerBlend` on `StateMachineLayer`).

### Evaluation Semantics
- **BlendState2D:** Computes inverse-distance-squared weights `1 / d^2` in `f64` from `(xInput, yInput)` to each `BlendAnimation2D`'s `(posX, posY)`, snapping to weight `1` if `d <= 1e-5` (tie-broken by child order), normalized to sum `1` over `[0..1]` animated properties.
- **Additive Layer Blending:** When `layerBlend == LayerBlendMode::Additive`, sampled float properties from the layer accumulate as relative deltas (`slot += sampled - rest_float`) on top of underlying layers rather than replacing them (`Override`/`Replace`).
- **Keyboard Input & Live Inspector:** `Instance::key(key_code, down)` evaluates `KeyboardListener` actions deterministically into inputs/triggers/queued events. `Instance::layer_debug_states()` exposes active state id/name and transition progress per layer; `Instance::force_state(layer_index, state_id)` allows preview debugging to force/solo a state.

## §3 Authoring Note: Image Mesh Generation (V4 Q7)
- `vbie-editor-core` provides `mesh_image_part { imageId, boneIds, density: "low"|"medium"|"high", falloff? }` to generate format `1.7` `Mesh` + `Skin` objects directly from an `Image` node's alpha silhouette (no registry or wire-format change).
- Pipeline: pixel-corner alpha contour tracing (`alpha >= 16`, hole loops refused), iterative Douglas–Peucker simplification (`1.5 px`), boundary edge subdivision so long straight limbs do not pinch, interior grid generation (`24/16/10 px` spacing), ear-clipping plus deterministic edge-adjacency constrained Delaunay flips, and smooth inverse-distance LBS weights `(d^2 + σ^2)^-2` (at most 4 bones, 512 vertices).
- Textured `0x14 OP_VERTICES` triangles rasterize seamlessly across shared internal edges (`anti_alias: false` in `vbie-raster`, `0.55` local-unit outward-normal clamped-miter clip expansion in `@vbie/web`, native `canvas.drawVertices` in `vbie_flutter`), relying on the texture's alpha channel for outer edges. Untextured vector meshes keep `anti_alias: true`.
- Reference fixture: `fixtures/mesh-image-arm.vbie.json` (2-bone capsule arm bent 60° with no gap at the joint midpoint).
