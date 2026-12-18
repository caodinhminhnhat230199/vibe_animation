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
*(Appended in T-26: `BlendState2D`, additive `LayerBlendMode`, `KeyboardListener` with `KeyEventKind`, extending `interaction` `400..499` skippable block without bumping `minRuntime`.)*
