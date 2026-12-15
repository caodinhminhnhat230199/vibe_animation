# core

Rust workspace. Layers from lowest to highest; a crate may only depend on crates below it.

0. `vbie-schema` - generated format v1 keys, defaults and enums from `spec/registry.json` (`src/generated.rs`, do not edit); no dependencies.
1. `vbie-draw` - draw list v1 encoder/decoder/debug text; 2D matrix and path types. No dependencies on other vbie crates.
2. `vbie-format` - binary + JSON v1 read/write, P0 migration, registry-driven validation; depends on `vbie-schema` only. Independent of `vbie-draw`.
3. `vbie-runtime` - scene graph, geometry and path effects, text shaping/layout/outlines (`pub mod text`, `rustybuzz` + `ttf-parser`, `TextCache`), Bone hierarchy, PointsPath linear blend skinning (`build/skin.rs`, `geom/skin.rs`), topological constraint graph & `f64` IK/spatial solver (`build/constraints.rs`, `geom/constraints/`), animation, state machines (inputs, pointer listeners, events), hit testing (`pub mod hit`, shared with the editor), draw-list emitter (including sibling mask grouping/emission in `emit/mask.rs`). Depends on `vbie-draw`, `vbie-format`, `vbie-schema`, `rustybuzz`, and `ttf-parser`.
4. `vbie-raster` - reference renderer: replays a draw list to RGBA with tiny-skia (layers, `mask.rs` alpha/luminance masks, images via PNG / jpeg-decoder) per the ADR-0004 replay rules; its pixels are the image goldens. Depends on `vbie-draw` only.
5. `vbie-ffi` / `vbie-wasm` - C ABI and WASM bindings over `vbie-runtime`; `vbie-ffi` also uses `vbie-format` and `vbie-draw`, `vbie-wasm` uses `vbie-draw`. `vbie-ffi` is the only crate allowed `unsafe`.
6. `vbie-editor-core` - the editor's document, commands, history, queries (`tree()` emits `"mask"` on masked Shapes), state-machine editing/preview (`sm_query.rs`, `sm_edit.rs`, `sm_link.rs`, `play.rs`) and SVG import (`svg.rs`, `svg_paint.rs`, `svg_bake.rs`); its geometry queries (`hitTest`, bounds) use `vbie_runtime::hit` and keep no copy. Depends on `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`, `vbie-raster` (`render_frame`), `usvg` (default features off: no text, fonts or svgz) and `schemars` (`command_schema`); no runtime crate depends on it.
7. `vbie-editor-wasm` / `vbie-cli` - wasm-bindgen bindings over `vbie-editor-core` (JSON commands and queries, zero-copy draw list; depends on `vbie-editor-core` only) and the `vbie` command line tool (`validate`, `convert`, `dump`, `render-png` over `vbie-runtime`, `vbie-format`, `vbie-draw`, `vbie-raster`; `import-svg` over `vbie-editor-core`).

### Format invariant

- An interaction-group entry stays skippable: an older runtime must render the file correctly without it (ADR-0003, Call 1; ADR-0007). `scripts/check-forward-compat.sh` checks it against the pre-P3 CLI.
- Only entries whose `since` equals the group's introducing `since` (1.1 for interaction) are skippable. Anything added to the group later (types, properties, enum values, widened owners, parents or targets) raises `minRuntime` as usual; codegen enforces this.
- Masks (`MaskMode`, `Shape.maskMode` `115`, `Shape.invert` `116`, `since: "1.1"` in `shapes`, plus draw list v1.1 opcodes `0x10 MASK_BEGIN`, `0x11 MASK_CONTENT`, `0x12 MASK_END`) are **not skippable**: using any mask raises `minRuntime` to `1.1`, unsetting drops it back to `1.0`, and pre-P3 runtimes reject masked files with `UnsupportedVersion` (verified by `scripts/check-forward-compat.sh`).
- Text (`FontAsset` `500`, `Text` `501`, `TextRun` `502`, enums `TextAlign`/`TextWrap`/`TextOverflow`, props `500–507`, `since: "1.2"` in non-skippable `text` group `[500, 599]`) is **not skippable**: any file using Text raises `minRuntime` to `1.2`, pre-P3 runtimes reject `fixtures/text.vbie.json` with `UnsupportedVersion`, and glyphs are shaped/outlined in core using standard `DEFINE_PATH`/`UPDATE_PATH`/`DRAW_PATH`/`FREE_PATH` opcodes (ADR-0008).
- Rig (`Bone` `600`, `Skin` `601`, `SkinBone` `602`, `VertexWeight` `603`, props `600–608`, `since: "1.3"`, plus `DistanceMode`, constraints `604–609`, props `609–621` `since: "1.4"`, in non-skippable `rig` group `[600, 699]`) raises `minRuntime` to `1.3` (bones/skin) or `1.4` (constraints/IK). Constraints solve topologically in core before LBS skinning and path/text emission (`constraintTargetId` uses `302 objectId`, separate from skippable `400 targetId`); `VERTICES` remains reserved for later triangle/image meshes. Pre-P3 runtimes reject `fixtures/rig-skin.vbie.json` and `fixtures/rig-ik.vbie.json` with `UnsupportedVersion` (ADR-0008).

### vbie-editor-core invariants (adding a command)

- A simple op goes `Command` -> `resolve` (`resolve.rs`) -> `Resolved` -> `edit::apply`, which returns the exact `Undo` records (flat-list `Insert` / `Remove` / `Prop`). The document is mutated nowhere else.
- A compound op expands into `Resolved` ops in `Editor::apply`, as `transform` does (`transform.rs`).
- The primitive `delete` also removes the interpolators that only deleted objects used (no orphans from deleting a keyed node, `ungroup` or `deleteAnimation`); compound ops that delete keyframes rely on it (`setInterpolation` still deletes the interpolator it replaces).
- Coalescing inside a transaction may drop only in-place `Prop` records (`Undo::prop_key`); any other record moves indices that later records depend on.
- A command that writes animatable values states how `keyed` routes it (P2c Call 7): to `setKeyframe` at the pose, or applied as in Design mode.
- `transform` on an object whose parent is not posed (not in the preview's `nodes()`) leaves it unchanged.
- `editor/src/core/types.ts` mirrors the Command / Query JSON by hand: change both sides together.
- Shared helpers live on `EditDocument` (`doc.rs`): `ancestors`, `children`, `float_or_default`; reuse them.
- A state-machine command validates what the runtime would silently disable.
- `SetVertexWeights` requires a Skin on the vertex's PointsPath and every referenced Bone to belong to that Skin; otherwise the runtime silently ignores weights. Deleting a `Skin` cascades sibling `VertexWeight`s on that path (and any keyframes on them) in one undo step.
- `AddConstraint` (`constraints.rs`) and `validate_set`/`validate_unset` enforce `Bone` parent for `IKConstraint`, first-artboard membership, self/IK-chain exclusion for `targetId` (including `Command::Set`/`Unset` on `chainCount`), geometry-bearing `Shape` for `FollowPathConstraint`, finite floats, `strength` `0..=1`, `chainCount` `1..=16`, and `distance >= 0`.
- Full contracts (Command/Query JSON, errors, APIs), sections "Calls" and "Contracts" of `docs/superpowers/plans/2026-12-09-vbie-p2a-editor-core.md` (P2a) and `docs/superpowers/plans/2026-12-10-vbie-p2b-drawing-properties.md` (P2b: nested `create`, `addShape`, `addPath`, `place`, `group`, `ungroup`, `duplicate`, `copy`/`paste`, `setSize`, `shape`/`path`/`snapTargets`, `import_svg`), including its "Controller addendum" (`clip_source`), `docs/superpowers/plans/2026-12-12-vbie-p2c-animation.md` (P2c: pose, animation commands, `keyed`, `animations`/`summary`, `render_frame`, `command_schema`), and `docs/superpowers/plans/2026-12-13-vbie-p3b-editor.md` (P3b: `stateMachines`/`events`, compound SM commands, cascading deletes, `play_*` preview session).

`tools/codegen` (`vbie-codegen`) is a build tool outside the layers: it reads `spec/registry.json` and writes `vbie-schema/src/generated.rs` and the TS and Dart schema files. Run it with `cargo run -p vbie-codegen` after every registry edit.

Lints are set at workspace level (`unsafe_code = "forbid"`, clippy `unwrap_used` / `expect_used` = deny; allowed in tests via `clippy.toml`). Crates use `[lints] workspace = true`, except `vbie-ffi`, which declares its own `[lints]` with `unsafe_code = "deny"`; each item that contains `unsafe` carries its own `#[allow(unsafe_code)]` (no crate-wide allow).
