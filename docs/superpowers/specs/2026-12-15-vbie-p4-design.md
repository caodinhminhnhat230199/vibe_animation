# vbie Phase 4 — Text and Rig: Design Specification

- **Status:** Accepted for P4 implementation (`feat/p4-text-rig`)
- **Date:** 2026-12-15
- **Scope:** P4a (Text), P4b (Bones & Skinning), P4c (Constraints & IK), plus `@vbie/editor` authoring tools and panels. Builds on ADR-0003 (format v1), ADR-0004 (draw list), ADR-0006 (editor), and ADR-0007 (state machine & masks).

## Architecture Overview

Consistent with P1–P3, **every computation runs deterministically in the Rust core** (`vbie-runtime` and `vbie-editor-core`). Web (`@vbie/web`, `@vbie/react`) and Flutter (`vbie_flutter`) remain replay-only canvases + input forwarders.

### Fixed Core Frame Evaluation Order

Each frame in `vbie-runtime::Instance::draw()` evaluates systems in one deterministic pipeline:
1. State machine advance & active animation pose sampling (base transforms, keyframed properties, `Text` / `TextRun` / `Bone` / `Constraint` properties).
2. Local transform hierarchy composition (`Artboard` → `Group` / `Bone` / `Shape` / `Image` / `Text`).
3. **Constraints & IK (P4c):** deterministic topological/file-order solver updating constrained node & bone world/local transforms.
4. **Bones & Skinning (P4b):** vertex deformation in world/target space producing deformed mesh outlines.
5. **Text Layout & Outline Shaping (P4a):** pure-Rust OpenType shaping (`rustybuzz` + `ttf-parser`), line wrapping, alignment, glyph-to-path outline conversion.
6. **Draw-list emission:** standard opcodes (`DEFINE_PATH`/`UPDATE_PATH`/`FILL_SOLID`/`CLIP_PATH`/masks) plus `VERTICES` if added for skinned meshes in P4b.

### Format Versioning (`minRuntime` Rules)

- P4 introduces two non-skippable format groups from `spec/registry.json` `reserved` ranges:
  - **`text` (`500..599`, `since: "1.2"`, non-skippable):** files using `FontAsset`, `Text`, or `TextRun` write `version: 1.2`, `minRuntime: 1.2`. Older `1.0`/`1.1` runtimes reject them cleanly with `UnsupportedVersion` rather than silently omitting text.
  - **`rig` (`600..699`, `since: "1.2"` or `"1.3"`, non-skippable):** added in P4b (`Bone`, `Skin`, `VertexWeight`/`Mesh`) and P4c (`IKConstraint`, `TransformConstraint`, etc.).
- Existing `1.0` and `1.1` files preserve their headers and goldens byte-for-byte.

---

## P4a — Text

### Format (`text` group `500..599`, `since: "1.2"`, non-skippable)
- **Enums:**
  - `TextAlign`: `left = 0`, `center = 1`, `right = 2`
  - `TextWrap`: `noWrap = 0`, `wrap = 1`
  - `TextOverflow`: `visible = 0`, `clip = 1`
- **Object Types:**
  - `500 FontAsset` (`parents: []`): embeds font binary bytes (`15 bytes`, reusing `ImageAsset`'s `bytes` property) and optional `3 name`.
  - `501 Text` (`parents: ["Artboard", "Group"]`): transform + layout box node (`name`, `x`, `y`, `rotation`, `scaleX`, `scaleY`, `width`, `height`, `opacity`, `originX`, `originY`, `blendMode`, plus `500 align`, `501 wrap`, `502 overflow`, `503 lineHeight`, `504 letterSpacing`). Can be a listener target (`400 targetId`) and animated (`302 objectId`).
  - `502 TextRun` (`parents: ["Text"]`): rich inline text span (`name`, `505 text`, `506 fontId` → `FontAsset`, `507 fontSize`, `201 color`). `TextRun` properties `text` (via runtime API `setText`), `fontSize`, `color` can vary; `fontSize` and `color` are keyframeable (`302 objectId`).

### Core Shaping, Outlines, & Runtime API
- **Dependencies:** Pure safe Rust `ttf-parser` + `rustybuzz` pinned at exact versions in `vbie-runtime` only (`#![forbid(unsafe_code)]`). Web/Flutter bundle zero font shapers.
- **Outline Emission:** Glyph outlines from `ttf_parser::Face::outline_glyph` are converted from font units (`EM * fontSize / units_per_em`, inverting Y from font Y-up to vbie Y-down, converting `quad_to` to exact degree-elevated cubic Beziers for `vbie_draw::Verb::Cubic`), concatenated per visible `TextRun` into one dynamic path ID per `TextRun`, and emitted with `DEFINE_PATH`/`UPDATE_PATH` + `FILL_SOLID` (multiplied by inherited opacity). `TextOverflow::Clip` emits an enclosing `SAVE`, `CLIP_PATH` (`[0, 0, width, height]`), draws, `RESTORE`.
- **Hostile-input budgets:** capped font asset count (`32`), font size (`4 MiB`), runs per document (`1024`), text byte length per run (`16 KiB`), total glyphs per `Text` node (`4096`), and outline verbs (`65536`), with malformed font bytes failing softly (run skipped without panicking).
- **Dynamic text API:** `setText(runName, value)` / `getText(runName)` in `vbie-runtime::Instance`, C FFI (`vbie_set_text`/`vbie_get_text`), WASM, `@vbie/web`, `@vbie/react`, and `vbie_flutter` (with pre-load queues and `reset()` restoring original file strings).
- **Editor UI:** `addFont` / `addText` commands and `fonts` / `text` queries in `vbie-editor-core`; bundled Apache-2.0 `Roboto-Regular.ttf` fallback + `.ttf`/`.otf` import; `Text (T)` toolbar tool; `TextSection` inspector in `DesignPanel` (live text editing, multi-run add/delete, font selector, size/color/lineHeight/letterSpacing with ◆ keyframe toggles, align/wrap/overflow).
- **Done criterion:** `fixtures/text.vbie.json` renders byte-identical draw lists and matching PNGs across `vbie-raster`, `@vbie/web`, and `vbie_flutter` (including iOS Metal/Impeller); runtime `setText` updates layout and pixels dynamically; binary size impact is measured and documented in `ADR-0008`.

---

## P4b — Bones and Skinning

- **Types (`600..699`, `rig` group, non-skippable):** `Bone` (`parents: ["Artboard", "Group", "Bone"]`, `x`, `y`, `rotation`, `scaleX`, `scaleY`, `length`), `Skin` / `WeightMap` binding a `PointsPath` (`Vertex` control points + tangents, or bound `Vertex` list) to bone indices and weights (`JointWeight` up to 4 influences per vertex).
- **Evaluation:** Linear blend skinning computes `∑ w_i * B_i * B_{i,bind}^{-1} * v_bind` in Rust (`vbie-runtime`), updating path geometry cleanly (`UPDATE_PATH`) or via `VERTICES` if needed for skinned triangles; because `vbie-runtime` can deform path vertices/handles in Rust and emit standard paths, existing replayers render skinned paths identically across platforms (and adding `VERTICES` `0x13` handles triangle mesh fills when weighted meshes are introduced).
- **Editor:** Bone creation tool (`B`), hierarchy lines on canvas, bone length/rotation handles, Skin bind workflow, vertex weight inspection/editing.

---

## P4c — Constraints and IK

- **Types (`600..699`, `rig` group):** `IKConstraint` (2-bone analytic law-of-cosines + N-bone FABRIK chain toward `targetId` with mix + invert/bend direction), `TransformConstraint` (copy/blend position, rotation, scale from `targetId`), `DistanceConstraint`, `FollowPathConstraint` (bind node position & tangent orientation along a `PointsPath` with parametric offset `t`).
- **Evaluation:** Deterministic fixed solver pass in `vbie-runtime` after base animation & before matrix composition/skinning (`MAX_CONSTRAINT_STEPS` cap against cyclic hostile references).
- **Editor:** Constraint panel + target picker on Artboard/Group/Shape/Bone nodes, live constraint preview during canvas drags & Animate playback, and a complete rigged character fixture verified across all 3 runtimes.
