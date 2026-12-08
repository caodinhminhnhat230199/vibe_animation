# vbie P1b — Shapes, paint, composition, animation (core) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every P1 feature of the design (groups, origin, opacity, all shapes, strokes, gradients, trim/dash, clip paths, blend modes, images, color/vertex keyframes, Elastic/Spring, speed) works in the Rust core and is pinned by draw list v1 (opcodes `0x06–0x0F`), its debug text and draw-list goldens, ready for P1c to replay on Web and Flutter.

**Architecture:** Registry entries + codegen give the format the new types (no format code changes). `vbie-draw` gains the v1 opcodes in encoder, decoder and debug text, frozen by an encoder-built contract golden. `vbie-runtime` is rebuilt around a scene graph: every animatable float/color becomes a slot in a flat per-artboard array, nodes form a tree with world transforms, geometry generators and path effects (trim, dash) run in the core, and the emitter applies the opacity fold-vs-layer rule, blend layers, relative-matrix clips, images and `UPDATE_PATH`/`FREE_PATH` for changing paths. Fixtures with goldens per feature group prove it.

**Tech Stack:** Rust (edition 2024, `thiserror`, `serde_json`), `vbie-codegen`, `cargo llvm-cov`, GitHub Actions. TS/Dart only regenerate their schema files (replay is P1c).

**Spec:** `docs/superpowers/specs/2026-12-08-vbie-p1-design.md` (section "P1b — Shapes, paint, composition, animation (core)"; constraints section). Format rules: `docs/adr/0003-format-v1.md`. Style reference: `docs/superpowers/plans/2026-12-08-vbie-p1a-format-v1.md`.

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml` (repo root); Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM.
- Workspace lints: `unsafe` only in `vbie-ffi`. No `unwrap`/`expect` outside tests.
- Core line coverage ≥ 90 % (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`).
- Layer rules: draw/format independent, runtime above, adapters thin. `vbie-draw` stays free of schema/format deps.
- ≤ ~400 changed lines per task excluding generated files, fixtures and goldens. One concept per module; split files beyond ~400 lines.
- Conventional commits, local only — branch `feat/p1-format-v1`, never push. Every commit message ends with a blank line and `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` (use `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"`).
- Keys (`typeKey`, `propertyKey`, enum values) are never renumbered; P1b adds entries and widens owners/parents/targets only.
- Anti-goal: a platform computing geometry. Trim, dash and shape outlines are computed in the core and emitted as path geometry.
- Golden files are never edited by hand: they are written by tests with `VBIE_UPDATE_GOLDEN=1`, inspected, committed. Existing `fixtures/golden/bounce/t*.{bin,txt}` stay byte-identical.
- Determinism: transcendental math in geometry and interpolators (`sin`, `cos`, `exp`, `powf`, `asin`, `sqrt` of non-squares) runs in f64 and is cast to f32 once, so macOS-generated goldens match Linux CI.
- Every value written to a draw list is finite.

Local shell (this Mac): run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.

## Calls (decisions this plan makes; record them in ADR-0004, Task 11)

1. **`since` stays `"1.0"`** (omitted) on every P1b entry, and `format.minor` stays 0: format 1.0 has not been released, so P1b completes 1.0 rather than evolving it. The ADR-0003 "Evolving v1" rules apply from the first release on.
2. **One node type `Group`** (key 2). The registry has no inheritance, so a separate `Node` type would add nothing.
3. **Dash list = `DashSegment` children** of `Dash`, one `length` each, in file order. They alternate on/off like SVG `stroke-dasharray`, and an odd count is repeated twice.
4. **Color keyframes = separate type `KeyframeColor`** with `colorValue: color`. A property has one kind, and `value` is float.
5. **Interpolators are types**: `HoldInterpolator`, `ElasticInterpolator`, `SpringInterpolator` beside `CubicInterpolator`. An absent `interp` means linear.
6. **Enum spellings avoid Dart reserved words**: `Easing { easeIn, easeOut, easeInOut }`. Property names are unique registry-wide, so the TrimPath mode is `mode` and the vertex kind is `vertexKind`.
7. **One path per Shape**: the geometry children of a Shape are concatenated, in file order, into one path. This changes the id test `path_ids_are_sequential_per_artboard` but leaves the bounce goldens unchanged.
8. **Path ids** are assigned in depth-first pre-order of the artboard tree (children in file order). A Shape gets the next id. A Stroke with a `TrimPath` or `Dash` child also gets the next id, for its effect path. Path id = index + 1.
9. **Blend mode** lives on Shape only and is expressed with `LAYER_BEGIN(opacity, blend)`. Paint opcodes carry no blend byte.
10. **Opacity rule**: a node opens a layer when `blendMode ≠ normal`, or when its opacity is < 1 and it has more than one drawable. A drawable is one Fill or Stroke on a Shape that has geometry, or one Image. When a node opens a layer, the layer opacity is the inherited factor × the node opacity, and the factor inside the layer resets to 1. Otherwise the node opacity multiplies the inherited factor, which is folded into paint alpha or IMAGE opacity. A node whose opacity is ≤ 0 is skipped together with its subtree.
11. **Origin** `originX/originY` are in local units: `local = T(x,y)·R(rotation)·S(scaleX,scaleY)·T(−originX,−originY)`. When both are 0 the matrix is exactly `Mat2D::from_trs`.
12. **Clip** emits `CLIP_PATH` after the clipped node's `TRANSFORM`. It carries the source path's matrix relative to the current CTM: `W⁻¹·S` in artboard space, computed in f64. If `W` is singular, the source path is empty, or the matrix is not finite, the node's subtree is skipped. A source Shape in another artboard makes the ClipPath ignored. The source draws normally, so a Shape without paint is a pure clip.
13. **Gradients are normalized in the core**: stops are sorted by position (stable) and clamped to [0, 1]. 0 stops → the paint is skipped. 1 stop → solid in that color. Degenerate geometry (linear `start == end`, radial `radius ≤ 0`) → solid in the last stop's color. Gradients therefore always reach a platform with ≥ 2 stops.
14. **Path lifecycle**: a path is DEFINEd when it first becomes non-empty and UPDATEd when its geometry changes. It is FREEd when its geometry becomes empty (zero verbs), and paint ops on an empty path are skipped. Replay contract: `UPDATE_PATH` on an unknown id behaves like `DEFINE_PATH`, and `FREE_PATH` on an unknown id is a no-op.
15. **Path effects** apply to Strokes only (the first `TrimPath` and the first `Dash` child; extra ones are ignored), trim first, then dash. Flattening tolerance is 0.1 local units. At most 10 000 dashes per path; beyond that the path is drawn undashed.
16. **Spring is normalized**: the segment's normalized time `t ∈ [0,1]` is the spring time in seconds, whatever the keyframe spacing. **Elastic** uses Penner's formulas with `amplitude` clamped to ≥ 1.
17. **Speed** multiplies `dt`. A non-positive speed means no playback; there is no reverse play in P1b.
18. **Images**: image id = 1-based index of the `ImageAsset` in file order (file-global). `DEFINE_IMAGE` is sent on the first draw and after `invalidate_paths`, only for assets that an Image in the drawn artboard references. An Image draws centered: rect `(−w/2, −h/2, w, h)`.
19. **Not animatable**: `uint`, `enum`, `bool` and `string` properties (e.g. `points`). A KeyedProperty on them is ignored, and so is one whose keyframe kind does not match the property kind.
20. **Vertex control points** `inX/inY/outX/outY` are offsets relative to the vertex, so moving a vertex moves its handles.

## Contracts (shared by every task)

### Registry additions (`spec/registry.json`; `since` omitted = 1.0)

Enums (value numbering is also the draw-list numbering where one exists):

| enum | values |
|---|---|
| ImageMime | png 0, jpeg 1 |
| VertexKind | straight 0, cubic 1 |
| TrimMode | sequential 0, synchronized 1 |
| StrokeCap | butt 0, round 1, square 2 |
| StrokeJoin | miter 0, round 1, bevel 2 |
| BlendMode | normal 0, multiply 1, screen 2, overlay 3, darken 4, lighten 5, colorDodge 6, colorBurn 7, hardLight 8, softLight 9, difference 10, exclusion 11 |
| Easing | easeIn 0, easeOut 1, easeInOut 2 |

Types (new, plus widened parents marked *):

| key | type | parents |
|---|---|---|
| 2 | Group | Artboard, Group |
| 3 | ImageAsset | — |
| 4 | Image | Artboard, Group |
| 100 | Shape* | Artboard, Group |
| 102 | Ellipse | Shape |
| 103 | Polygon | Shape |
| 104 | Star | Shape |
| 105 | PointsPath | Shape |
| 106 | Vertex | PointsPath |
| 107 | ClipPath | Artboard, Group, Shape |
| 108 | TrimPath | Stroke |
| 109 | Dash | Stroke |
| 110 | DashSegment | Dash |
| 201 | SolidColor* | Fill, Stroke |
| 202 | Stroke | Shape |
| 203 | LinearGradient | Fill, Stroke |
| 204 | RadialGradient | Fill, Stroke |
| 205 | GradientStop | LinearGradient, RadialGradient |
| 304 | KeyframeColor | KeyedProperty |
| 305 | HoldInterpolator | — |
| 306 | ElasticInterpolator | — |
| 307 | SpringInterpolator | — |

Properties (new, plus widened owners/targets marked *):

| key | property | kind | owners | required / default |
|---|---|---|---|---|
| 3 | name* | string | Artboard, Group, Shape, Image, Animation | `""` |
| 4, 5 | x*, y* | float | Group, Shape, Image, Vertex | 0 |
| 6 | rotation* | float | Group, Shape, Image | 0 |
| 7, 8 | scaleX*, scaleY* | float | Group, Shape, Image | 1 |
| 9, 10 | width*, height* | float | Artboard, Rect, Ellipse, Polygon, Star, Image | required |
| 11 | opacity | float | Group, Shape, Image | 1 |
| 12, 13 | originX, originY | float | Group, Shape, Image | 0 |
| 14 | assetId | id, targets [ImageAsset] | Image | required |
| 15 | bytes | bytes | ImageAsset | required |
| 16 | mime | enum ImageMime | ImageAsset | required |
| 100 | cornerRadius | float | Rect, Polygon, Star | 0 |
| 101 | points | uint | Polygon, Star | 5 |
| 102 | innerRadius | float (fraction of outer) | Star | 0.5 |
| 103 | closed | bool | PointsPath | false |
| 104 | vertexKind | enum VertexKind | Vertex | `"straight"` |
| 105–108 | inX, inY, outX, outY | float | Vertex | 0 |
| 109 | sourceId | id, targets [Shape] | ClipPath | required |
| 110 | start | float | TrimPath | 0 |
| 111 | end | float | TrimPath | 1 |
| 112 | offset | float (TrimPath: fraction; Dash: local units) | TrimPath, Dash | 0 |
| 113 | mode | enum TrimMode | TrimPath | `"sequential"` |
| 114 | length | float | DashSegment | required |
| 200 | fillRule* | enum FillRule | Fill, ClipPath | `"nonzero"` |
| 201 | color* | color | SolidColor, GradientStop | required |
| 202 | thickness | float | Stroke | 1 |
| 203 | cap | enum StrokeCap | Stroke | `"butt"` |
| 204 | join | enum StrokeJoin | Stroke | `"miter"` |
| 205 | miterLimit | float | Stroke | 4 |
| 206–209 | startX, startY, endX, endY | float | LinearGradient | 0 |
| 210, 211 | centerX, centerY | float | RadialGradient | 0 |
| 212 | radius | float | RadialGradient | 0 |
| 213 | position | float | GradientStop | required |
| 214 | blendMode | enum BlendMode | Shape | `"normal"` |
| 302 | objectId* | id, targets [Group, Shape, Image, Rect, Ellipse, Polygon, Star, Vertex, Stroke, SolidColor, LinearGradient, RadialGradient, GradientStop, TrimPath, Dash, DashSegment] | KeyedProperty | required |
| 304 | time* | float | Keyframe, KeyframeColor | required |
| 306 | interp* | id, targets [CubicInterpolator, HoldInterpolator, ElasticInterpolator, SpringInterpolator] | Keyframe, KeyframeColor | optional |
| 311 | speed | float | Animation | 1 |
| 312 | colorValue | color | KeyframeColor | required |
| 313 | amplitude | float | ElasticInterpolator | 1 |
| 314 | period | float | ElasticInterpolator | 0.3 |
| 315 | easing | enum Easing | ElasticInterpolator | `"easeOut"` |
| 316 | mass | float | SpringInterpolator | 1 |
| 317 | stiffness | float | SpringInterpolator | 100 |
| 318 | damping | float | SpringInterpolator | 10 |

Totals after P1b: 29 types, 65 properties, 9 enums.

### Draw list v1 (little-endian, no padding; `0x01–0x05` unchanged)

| op | name | payload after the opcode byte |
|---|---|---|
| 0x01 | DEFINE_PATH | `id u32 \| verbCount u32 \| verb u8 × verbCount \| pointCount u32 \| (x f32, y f32) × pointCount` |
| 0x02 | SAVE | — |
| 0x03 | RESTORE | — |
| 0x04 | TRANSFORM | `a b c d tx ty` f32 × 6 (concatenated) |
| 0x05 | FILL_SOLID | `pathId u32 \| argb u32 \| rule u8` |
| 0x06 | UPDATE_PATH | same as DEFINE_PATH (replaces the geometry of `id`) |
| 0x07 | FREE_PATH | `id u32` |
| 0x08 | CLIP_PATH | `pathId u32 \| rule u8 \| a b c d tx ty f32 × 6` (path matrix relative to the current CTM; intersects the clip until the enclosing RESTORE / LAYER_END) |
| 0x09 | FILL_LINEAR | `pathId u32 \| rule u8 \| x0 y0 x1 y1 f32 × 4 \| stopCount u32 \| (position f32, argb u32) × stopCount` |
| 0x0A | FILL_RADIAL | `pathId u32 \| rule u8 \| cx cy radius f32 × 3 \| stopCount u32 \| stops` |
| 0x0B | STROKE | `pathId u32 \| thickness f32 \| cap u8 \| join u8 \| miterLimit f32 \| paintKind u8 \| paint` where paintKind 0 = solid `argb u32`; 1 = linear `x0 y0 x1 y1 f32 × 4, stopCount u32, stops`; 2 = radial `cx cy radius f32 × 3, stopCount u32, stops` |
| 0x0C | LAYER_BEGIN | `opacity f32 \| blend u8` (opens an isolated group; brackets like SAVE) |
| 0x0D | LAYER_END | — (composites with the opacity/blend of the matching LAYER_BEGIN; restores like RESTORE) |
| 0x0E | DEFINE_IMAGE | `id u32 \| mime u8 \| byteLength u32 \| bytes` |
| 0x0F | IMAGE | `id u32 \| x y width height f32 × 4 \| opacity f32` (rect in the current CTM) |

Enum bytes: verb Move 0, Line 1, Cubic 2, Close 3; rule nonzero 0, evenodd 1; cap/join/blend/mime = registry numbering above; paintKind solid 0, linear 1, radial 2. Unknown values are decode errors (`UnknownFillRule` for rules; `UnknownValue { offset, field, value }` with `field` ∈ `"cap" "join" "paint" "blend" "mime"`, Display `unknown {field} {value} at offset {offset}`; offset = that byte).

### Debug text (one line per command; numbers via `num`; names lowercase as listed)

```
UPDATE_PATH <id> <verbs and points exactly as DEFINE_PATH>
FREE_PATH <id>
CLIP_PATH <id> <rule> <a> <b> <c> <d> <tx> <ty>
FILL_LINEAR <id> <rule> <x0> <y0> <x1> <y1>[ <position> 0x<argb8>]*
FILL_RADIAL <id> <rule> <cx> <cy> <radius>[ <position> 0x<argb8>]*
STROKE <id> <thickness> <cap> <join> <miterLimit> solid 0x<argb8>
STROKE <id> <thickness> <cap> <join> <miterLimit> linear <x0> <y0> <x1> <y1>[ <position> 0x<argb8>]*
STROKE <id> <thickness> <cap> <join> <miterLimit> radial <cx> <cy> <radius>[ <position> 0x<argb8>]*
LAYER_BEGIN <opacity> <blend>
LAYER_END
DEFINE_IMAGE <id> <mime> <byteLength>
IMAGE <id> <x> <y> <width> <height> <opacity>
```

Names: rule `nonzero|evenodd`; cap `butt|round|square`; join `miter|round|bevel`; mime `png|jpeg`; blend `normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion` (CSS spelling, index = value).

### Frame structure (runtime emitter)

```
path section   — per path in id order: DEFINE_PATH | UPDATE_PATH | FREE_PATH (lifecycle, Call 14)
image section  — first draw / after invalidate: DEFINE_IMAGE per referenced asset, id order
SAVE
TRANSFORM fit
  CLIP_PATH* for artboard-level ClipPath children
  node* (artboard children, file order)
RESTORE

node = skip if opacity ≤ 0
       SAVE, TRANSFORM local, CLIP_PATH* (ClipPath children, file order),
       [LAYER_BEGIN opacity blend], body, [LAYER_END], RESTORE
body: Group → child nodes in file order; Shape → its Fill/Stroke paints in file order;
      Image → IMAGE id (−w/2, −h/2, w, h) opacity
```

Paint alpha folding: `a' = clamp(round_half_away(a × factor), 0, 255)` on each argb (solid and every stop); factor 1 leaves the color untouched.

## Review Focus

1. A tiny dash pattern on a long path (`DashSegment length 0.001` on a 10 000-unit path) must not explode into millions of segments → the path is drawn undashed beyond 10 000 dashes — Task 5 `dash_too_many_returns_input`.
2. A clipped group animated through `scaleX = 0` (pop-in) → no NaN/inf in the draw list; the subtree is skipped for that frame — Task 9 `clip_with_singular_world_skips_subtree`.
3. A trim animated to `start == end` → never a zero-verb `DEFINE/UPDATE_PATH`; `FREE_PATH`, no `STROKE`, then `DEFINE_PATH` when it grows back — Task 10 `trim_to_empty_frees_then_redefines`.
4. Gradients with 0/1 stops, unsorted or out-of-range positions, `start == end`, `radius 0` → the same picture on every platform (Flutter asserts ≥ 2 colors; Canvas draws nothing for a zero-length linear) → normalized in the core — Task 8 `gradient_normalization`.
5. Goldens generated on macOS must match on Linux CI → f64 transcendental math (Global Constraints); the CI `rust` job (ubuntu) runs every golden — Task 7 `fixtures_match_goldens` in CI.

---

## File Structure

```
spec/registry.json                                        # T1 P1b entries
core/tools/codegen/src/registry.rs                        # T1 generated-name clash check
core/crates/vbie-schema/src/{generated.rs (gen), lib.rs}  # T1
runtimes/web/src/generated/schema.ts, runtimes/flutter/lib/src/generated/schema.dart  # T1 generated
runtimes/web/test/schema.test.ts, runtimes/flutter/test/schema_test.dart              # T1
core/crates/vbie-format/src/json.rs                       # T1 carry-over (first id kept)
core/crates/vbie-format/tests/{json.rs, binary.rs}        # T1
docs/adr/0003-format-v1.md                                # T1 one sentence
core/crates/vbie-draw/src/encoder.rs                      # T2/T3 opcodes, encoder methods
core/crates/vbie-draw/src/paint.rs                        # T2 GradientStop, Paint, StrokeStyle, StrokeCap, StrokeJoin; T3 BlendMode, ImageMime
core/crates/vbie-draw/src/decoder.rs                      # T2/T3
core/crates/vbie-draw/src/debug.rs                        # T2/T3
core/crates/vbie-draw/src/mat2d.rs                        # T9 invert
core/crates/vbie-draw/tests/contract.rs                   # T3
fixtures/golden/contract/drawlist.{bin,txt}               # T3 generated
core/crates/vbie-runtime/src/geom/{mod.rs, shapes.rs}     # T4
core/crates/vbie-runtime/src/geom/{measure.rs, trim.rs, dash.rs}  # T5
core/crates/vbie-runtime/src/animation/{interpolator.rs, elastic.rs, spring.rs, keyed.rs, color.rs}  # T6
core/crates/vbie-runtime/src/build/{mod.rs, slots.rs, scene.rs, anim.rs}  # T7 (file.rs shrinks to File API); T8–T10 extend scene.rs
core/crates/vbie-runtime/src/model/{mod.rs, artboard.rs, scene.rs, paint.rs, path.rs}  # T7 (shape.rs deleted); T8–T10 extend
core/crates/vbie-runtime/src/{instance.rs, emit.rs}       # T7 emitter split; T8–T10 extend
core/crates/vbie-runtime/tests/golden.rs                  # T7 generalized harness
core/crates/vbie-runtime/tests/{scene.rs, paint.rs, clip.rs, effects.rs}  # T7–T10 JSON-driven behavior tests
fixtures/{groups,shapes,paint,clip,images,effects,animation,kitchen-sink}.vbie.json  # T7–T11
fixtures/kitchen-sink.vbie                                 # T11 (vbie convert)
fixtures/golden/<fixture>/{t,s}{0000,0250,0500,1000}.{bin,txt}  # T7–T11 generated
core/crates/vbie-cli/tests/cli.rs                         # T11
docs/adr/0004-draw-list-v1.md, AGENTS.md, core/AGENTS.md, .github/workflows/ci.yml  # T11
```

---

### Task 1: Registry P1b entries, codegen name-clash check, JSON first-id carry-over

**Files:**
- Modify: `spec/registry.json` (tables above), `core/tools/codegen/src/registry.rs`, `core/crates/vbie-schema/src/lib.rs` (tests), `core/crates/vbie-format/src/json.rs:226-245` (`ObjectSeed::visit_map`), `docs/adr/0003-format-v1.md`
- Generate: `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`
- Test: `core/tools/codegen/src/registry.rs` (unit), `core/crates/vbie-format/tests/{json.rs, binary.rs}`, `runtimes/web/test/schema.test.ts`, `runtimes/flutter/test/schema_test.dart`

**Interfaces:**
- Consumes: existing codegen `registry::load`, `check_reserved`; `vbie_format::{read_json, read_binary, write_json, write_binary}`.
- Produces (generated, used by Tasks 6–11): `vbie_schema::types::{GROUP, IMAGE_ASSET, IMAGE, ELLIPSE, POLYGON, STAR, POINTS_PATH, VERTEX, CLIP_PATH, TRIM_PATH, DASH, DASH_SEGMENT, STROKE, LINEAR_GRADIENT, RADIAL_GRADIENT, GRADIENT_STOP, KEYFRAME_COLOR, HOLD_INTERPOLATOR, ELASTIC_INTERPOLATOR, SPRING_INTERPOLATOR}`, `props::{OPACITY, ORIGIN_X, …, BLEND_MODE, SPEED, COLOR_VALUE, AMPLITUDE, PERIOD, EASING, MASS, STIFFNESS, DAMPING}`, enums `ImageMime, VertexKind, TrimMode, StrokeCap, StrokeJoin, BlendMode, Easing` (each `from_u32`).
- Codegen: `fn check_generated_clash(name: &str) -> Result<(), String>` — `Err("name \"<name>\" clashes with a generated name")` when `name` ends with `Since` or is one of `TypeKey PropertyKey FormatVersion Kind DefaultValue TypeDef EnumValue PropDef`; called for every enum and type name.

- [ ] **Step 1: Write failing tests**
  - codegen `real_registry_is_valid`: update to 29 types, 65 properties, 9 enums.
  - codegen `rejects_generated_name_clash`: enum `TypeKeySince` → `Err` containing `name "TypeKeySince" clashes with a generated name`; enum `PropertyKey` → same message for `PropertyKey`; type `FillRuleSince` → `Err` containing `type FillRuleSince:`.
  - codegen `emits_p1b_entries`: `rust()` contains `pub const SPRING_INTERPOLATOR: u16 = 307;` and `ColorDodge = 6,`; `ts()` contains `  easeInOut: 2,`; `dart()` contains `  static const blendMode = 214;`.
  - schema `p1b_lookups`: `type_by_name("Group").map(|t| t.key) == Some(2)`; `prop_def(props::BLEND_MODE).unwrap().default == DefaultValue::Enum(0)`; `BlendMode::from_u32(11) == Some(BlendMode::Exclusion)`; `prop_def(props::INTERP).unwrap().targets.len() == 4`; `prop_def(props::X).unwrap().owned_by(types::VERTEX)`; `type_def(types::SOLID_COLOR).unwrap().parents_text == "Fill or Stroke"`.
  - TS `p1b_keys`: `PropertyKey.blendMode === 214`, `BlendMode.exclusion === 11`, `TypeKey.Group === 2`. Dart `p1b keys`: `TypeKey.springInterpolator == 307`, `Easing.easeInOut == 2`.
  - format `tests/binary.rs` `p1b_types_round_trip`: a valid document using every new type (Group in Group, Shape with every geometry, Vertex both kinds, Fill + Stroke with every paint, TrimPath, Dash + 2 DashSegment, ClipPath, ImageAsset `bytes [0x89, 0x50]` `mime png` + Image, KeyframeColor, the three new interpolators, Animation `speed 2`) → `read_binary(&write_binary(&d))` and `read_json(write_json(&d))` both give `d` with a zero report; written header bytes 8..12 are `01 00 00 00` (minRuntime 1.0).
  - format `tests/binary.rs` `image_asset_reference_type_is_checked`: Image `assetId` → Artboard id → `WrongParentType { id: <image id>, expected: "ImageAsset" }`.
  - Carry-over (a), `tests/json.rs` `unknown_type_with_duplicate_still_seeds_orphans`: objects `Artboard 1`, `{"type":"Zz","x":1,"x":2,"id":7}`, `{"type":"Fill","id":8,"parentId":7}` → `Ok`, objects `[Artboard]`, report `unknown_types 1, dropped_objects 1`. Mirror `tests/binary.rs` `binary_unknown_type_with_duplicate_still_seeds_orphans`: same objects in binary (unknown type 900 with key 4 twice, then key 1 = 7) → same result.
- [ ] **Step 2:** `cargo test -p vbie-codegen -p vbie-schema -p vbie-format` → FAIL (counts, missing consts, JSON case returns `MissingParent { id: 8, parent_id: 7 }`).
- [ ] **Step 3: Implement.** Registry entries exactly as the Contracts tables. `check_generated_clash` in `registry.rs` beside `check_reserved`. JSON: in `visit_map`, after a duplicate (`has_dup`) still push the first `id` field: the guard becomes `Field::Prop(def) if !has_dup || (def.key == props::ID && !fields.iter().any(|(d, _)| d.key == props::ID))`. ADR-0003 "Evolving v1", append: "`since` is coarse: it versions a whole type, property or enum value, never a single owner, parent or target, so widening any of them bumps the entry's `since`." Run `cargo run -p vbie-codegen`.
- [ ] **Step 4: Verify**
  - `cargo test --workspace` → `test result: ok` everywhere (bounce goldens unchanged); `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → clean.
  - `cargo run -p vbie-codegen && git status --porcelain -- crates/vbie-schema/src/generated.rs ../runtimes/web/src/generated ../runtimes/flutter/lib/src/generated` after committing → empty.
  - `pnpm --filter @vbie/web test`, `pnpm --filter @vbie/web exec tsc --noEmit` → PASS; in `runtimes/flutter`: `fvm flutter test test/schema_test.dart`, `fvm dart analyze --fatal-infos`, `fvm dart format --set-exit-if-changed lib/src/generated` → PASS / no changes.
- [ ] **Step 5: Commit** `feat(spec): register P1b types, properties and enums` (+ Co-Authored-By line).

---

### Task 2: Draw list v1 — paths, clip, fills, stroke (0x06–0x0B)

**Files:**
- Create: `core/crates/vbie-draw/src/paint.rs`
- Modify: `core/crates/vbie-draw/src/{lib.rs, encoder.rs, decoder.rs, debug.rs}`

**Interfaces:**
- Produces (re-exported from `vbie_draw`):
  - `pub struct GradientStop { pub position: f32, pub argb: u32 }` (`Debug, Clone, Copy, PartialEq`)
  - `#[repr(u8)] pub enum StrokeCap { Butt = 0, Round = 1, Square = 2 }`, `#[repr(u8)] pub enum StrokeJoin { Miter = 0, Round = 1, Bevel = 2 }`, each with `pub fn from_u8(v: u8) -> Option<Self>` (`Debug, Clone, Copy, PartialEq, Eq`)
  - `pub struct StrokeStyle { pub thickness: f32, pub cap: StrokeCap, pub join: StrokeJoin, pub miter_limit: f32 }` (`Debug, Clone, Copy, PartialEq`)
  - `pub enum Paint { Solid(u32), Linear { start: [f32; 2], end: [f32; 2], stops: Vec<GradientStop> }, Radial { center: [f32; 2], radius: f32, stops: Vec<GradientStop> } }` (`Debug, Clone, PartialEq`)
  - `Encoder::{update_path(&mut self, id: u32, path: &Path), free_path(&mut self, id: u32), clip_path(&mut self, path_id: u32, rule: FillRule, m: Mat2D), fill_linear(&mut self, path_id: u32, rule: FillRule, start: [f32; 2], end: [f32; 2], stops: &[GradientStop]), fill_radial(&mut self, path_id: u32, rule: FillRule, center: [f32; 2], radius: f32, stops: &[GradientStop]), stroke(&mut self, path_id: u32, style: &StrokeStyle, paint: &Paint)}`
  - `Command::{UpdatePath { id: u32, path: Path }, FreePath { id: u32 }, ClipPath { path_id: u32, rule: FillRule, matrix: Mat2D }, FillLinear { path_id: u32, rule: FillRule, start: [f32; 2], end: [f32; 2], stops: Vec<GradientStop> }, FillRadial { path_id: u32, rule: FillRule, center: [f32; 2], radius: f32, stops: Vec<GradientStop> }, Stroke { path_id: u32, style: StrokeStyle, paint: Paint }}`
  - `DecodeError::UnknownValue { offset: usize, field: &'static str, value: u8 }`

- [ ] **Step 1: Write failing tests** (unit tests in `encoder.rs`, `decoder.rs`, `debug.rs`)
  - `encode_update_path_bytes`: `update_path(2, &Path { verbs: vec![Verb::Move], points: vec![[1.0, 2.0]] })` → `[0x06, 2,0,0,0, 1,0,0,0, 0, 1,0,0,0, 0,0,0x80,0x3f, 0,0,0,0x40]`.
  - `encode_free_path_bytes`: `free_path(9)` → `[0x07, 9,0,0,0]`.
  - `encode_clip_path_bytes`: `clip_path(3, FillRule::EvenOdd, Mat2D::IDENTITY)` → `[0x08, 3,0,0,0, 1]` + LE f32 of `1,0,0,1,0,0`.
  - `encode_fill_linear_bytes`: `fill_linear(1, NonZero, [0.,0.], [10.,0.], &[stop(0., 0xffff0000), stop(1., 0x800000ff)])` → `[0x09, 1,0,0,0, 0, 0,0,0,0, 0,0,0,0, 0,0,0x20,0x41, 0,0,0,0, 2,0,0,0, 0,0,0,0, 0,0,0xff,0xff, 0,0,0x80,0x3f, 0xff,0,0,0x80]`.
  - `encode_stroke_solid_bytes`: `stroke(1, &StrokeStyle { thickness: 2., cap: Round, join: Bevel, miter_limit: 4. }, &Paint::Solid(0xff000000))` → `[0x0B, 1,0,0,0, 0,0,0,0x40, 1, 2, 0,0,0x80,0x40, 0, 0,0,0,0xff]`.
  - `roundtrip_v1_paths_and_paints`: one of each new command (stroke in all three paint kinds, radial fill with 3 stops) → `decode(encode) == cmds`.
  - `decode_rejects_unknown_values`: STROKE with cap byte 3 → `UnknownValue { offset: 9, field: "cap", value: 3 }`; join 3 → `{ offset: 10, field: "join", value: 3 }`; paintKind 3 → `{ offset: 15, field: "paint", value: 3 }`; FILL_LINEAR rule 2 → `UnknownFillRule { offset: 5, rule: 2 }`; CLIP_PATH rule 2 → `UnknownFillRule { offset: 5, rule: 2 }`.
  - `decode_huge_stop_count_is_truncated`: FILL_LINEAR with stopCount `ff ff ff ff` → `Truncated { .. }` (no allocation: `take` before `Vec`).
  - `decode_truncated_in_every_prefix`: extend `sample()` with the new commands; every prefix returns without panic.
  - `debug_v1_paint_lines`, exact text: `UPDATE_PATH 2 M 1.000 2.000`, `FREE_PATH 9`, `CLIP_PATH 3 evenodd 1.000 0.000 0.000 1.000 0.000 0.000`, `FILL_LINEAR 1 nonzero 0.000 0.000 10.000 0.000 0.000 0xffff0000 1.000 0x800000ff`, `FILL_RADIAL 1 evenodd 5.000 5.000 5.000 0.000 0xffffffff 0.500 0xff00ff00 1.000 0x00000000`, `STROKE 1 2.000 round bevel 4.000 solid 0xff000000`, `STROKE 1 1.500 butt miter 4.000 linear 0.000 0.000 10.000 0.000 0.000 0xffff0000 1.000 0x800000ff`, `STROKE 1 3.000 square round 10.000 radial 5.000 5.000 5.000 0.000 0xffffffff 1.000 0x00000000`.
- [ ] **Step 2:** `cargo test -p vbie-draw` → FAIL (not defined).
- [ ] **Step 3: Implement** per the draw-list table. DEFINE/UPDATE share one private path-body writer and reader; stops are read with one bounded `take(count * 8)` (`checked_mul`, else `Truncated`); the debug path text is shared by DEFINE_PATH and UPDATE_PATH.
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt → PASS; bounce goldens unchanged (`git status --porcelain ../fixtures/golden` → empty).
- [ ] **Step 5: Commit** `feat(draw): encode and decode path, clip, gradient fill and stroke opcodes` (+ Co-Authored-By line).

---

### Task 3: Draw list v1 — layers and images (0x0C–0x0F), contract golden

**Files:**
- Modify: `core/crates/vbie-draw/src/{paint.rs, lib.rs, encoder.rs, decoder.rs, debug.rs}`
- Create: `core/crates/vbie-draw/tests/contract.rs`, `fixtures/golden/contract/drawlist.{bin,txt}` (generated)

**Interfaces:**
- Consumes: Task 2 types.
- Produces: `#[repr(u8)] pub enum BlendMode { Normal = 0, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight, SoftLight, Difference, Exclusion = 11 }`, `#[repr(u8)] pub enum ImageMime { Png = 0, Jpeg = 1 }`, each with `from_u8`; `Encoder::{layer_begin(&mut self, opacity: f32, blend: BlendMode), layer_end(&mut self), define_image(&mut self, id: u32, mime: ImageMime, bytes: &[u8]), image(&mut self, id: u32, rect: [f32; 4], opacity: f32)}`; `Command::{LayerBegin { opacity: f32, blend: BlendMode }, LayerEnd, DefineImage { id: u32, mime: ImageMime, bytes: Vec<u8> }, Image { id: u32, rect: [f32; 4], opacity: f32 }}`.
- Contract golden (P1c's TS/Dart decoders replay it): built in this exact order:
  ```
  define_path(1, M 0 0 L 10 0 C 10 5 5 10 0 10 Z)   define_path(2, Path::rect(20, 10))
  update_path(2, Path::rect(30, 10))                 define_image(1, Png, [0x89, 0x50, 0x4e, 0x47])
  define_image(2, Jpeg, [0xff, 0xd8, 0xff])          save   transform(1,0,0,1,10,20)
  clip_path(2, EvenOdd, Mat2D([1,0,0,1,0.5,-0.5]))   layer_begin(0.5, Normal)
  fill_solid(1, 0x80ff0000, NonZero)                 fill_linear(1, NonZero, [0,0], [10,0], [(0, 0xffff0000), (1, 0x800000ff)])
  fill_radial(1, EvenOdd, [5,5], 5, [(0, 0xffffffff), (0.5, 0xff00ff00), (1, 0x00000000)])
  stroke(1, {2, Butt, Miter, 4}, Solid(0xff000000)) stroke(1, {1.5, Round, Round, 4}, Linear([0,0]→[10,0], same 2 stops))
  stroke(1, {3, Square, Bevel, 10}, Radial([5,5], 5, same 3 stops))
  image(1, [-5,-5,10,10], 0.75)   image(2, [0,0,4,3], 1)
  for blend in Multiply..=Exclusion: layer_begin(1, blend), layer_end
  layer_end   restore   free_path(1)
  ```

- [ ] **Step 1: Write failing tests**
  - `encode_layer_bytes`: `layer_begin(0.5, Multiply)` → `[0x0C, 0,0,0,0x3f, 1]`; `layer_end()` → `[0x0D]`.
  - `encode_image_bytes`: `define_image(1, Png, &[0x89, 0x50])` → `[0x0E, 1,0,0,0, 0, 2,0,0,0, 0x89,0x50]`; `image(1, [-5.,-5.,10.,10.], 0.75)` → `[0x0F, 1,0,0,0, 0,0,0xa0,0xc0, 0,0,0xa0,0xc0, 0,0,0x20,0x41, 0,0,0x20,0x41, 0,0,0x40,0x3f]`.
  - `decode_rejects_unknown_blend_and_mime`: LAYER_BEGIN blend 12 → `UnknownValue { offset: 5, field: "blend", value: 12 }`; DEFINE_IMAGE mime 2 → `UnknownValue { offset: 5, field: "mime", value: 2 }`.
  - `decode_huge_image_length_is_truncated`: byteLength `ff ff ff ff` → `Truncated { .. }`.
  - `debug_layer_and_image_lines`: `LAYER_BEGIN 0.500 multiply`, `LAYER_BEGIN 1.000 color-dodge`, `LAYER_END`, `DEFINE_IMAGE 1 png 2`, `DEFINE_IMAGE 2 jpeg 3`, `IMAGE 1 -5.000 -5.000 10.000 10.000 0.750`.
  - `tests/contract.rs` `contract_matches_golden`: builds the sequence above; with `VBIE_UPDATE_GOLDEN=1` writes `fixtures/golden/contract/drawlist.{bin,txt}`, else asserts both equal; also `debug_dump(&decode(bin)?) == txt`.
  - `contract_covers_everything`: decoding the golden yields every opcode `0x01..=0x0F`, all 4 verbs, both fill rules, all 3 caps, all 3 joins, all 3 paint kinds, all 12 blend modes, both mimes, and at least one argb whose alpha is neither `0x00` nor `0xff`.
  - `contract_prefixes_never_panic`: every prefix of the golden bytes decodes to `Ok` or `Err`.
- [ ] **Step 2:** `cargo test -p vbie-draw` → FAIL.
- [ ] **Step 3: Implement**; run `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-draw --test contract`, read the `.txt`, check every line against the debug contract by eye.
- [ ] **Step 4: Verify** `cargo test --workspace` (without the env var), clippy, fmt → PASS; `cargo llvm-cov --package vbie-draw --fail-under-lines 90` → PASS.
- [ ] **Step 5: Commit** `feat(draw): add layer and image opcodes and the draw list v1 contract golden` (+ Co-Authored-By line).

---

### Task 4: Geometry generators

**Files:**
- Create: `core/crates/vbie-runtime/src/geom/{mod.rs, shapes.rs}`
- Modify: `core/crates/vbie-runtime/src/lib.rs` (`mod geom;`)

**Interfaces:**
- Produces (`pub(crate)` in `geom`):
  - `const KAPPA: f32 = 0.552_284_75;` (4/3·(√2 − 1))
  - `fn rounded_polygon(vertices: &[[f32; 2]], radius: f32) -> Path`
  - `fn rect(width: f32, height: f32, corner_radius: f32) -> Path` — `rounded_polygon` of TL, TR, BR, BL around the origin
  - `fn ellipse(width: f32, height: f32) -> Path`
  - `fn polygon(width: f32, height: f32, points: u32, corner_radius: f32) -> Path`
  - `fn star(width: f32, height: f32, points: u32, inner_radius: f32, corner_radius: f32) -> Path`
  - `struct PathVertex { pub x: f32, pub y: f32, pub in_x: f32, pub in_y: f32, pub out_x: f32, pub out_y: f32, pub cubic: bool }`; `fn points_path(vertices: &[PathVertex], closed: bool) -> Path`
- Rules (the tests pin them):
  - `rounded_polygon`, `radius ≤ 0`: `M V0 L V1 … L Vn-1 Z`. Otherwise, per vertex: `d = min(r, |V−P|/2, |N−V|/2)`, `A = V + unit(P−V)·d`, `B = V + unit(N−V)·d`, control points `A + (V−A)·KAPPA` and `B + (V−B)·KAPPA`. The path is `M B0`, then for i = 1..n `L Ai C … Bi`, then `L A0 C … B0 Z`. A vertex with `d == 0` is sharp: it emits `L V` (vertex 0 then starts with `M V0` and adds nothing at the end).
  - `ellipse`: start at top `(0, −ry)`, four cubics clockwise with `KAPPA·rx`, `KAPPA·ry`, then `Z`.
  - `polygon` / `star`: `n = max(points, 3)`, `rx = w/2`, `ry = h/2`. Polygon vertex i sits at angle `−π/2 + 2πi/n`. A star has 2n vertices at `−π/2 + πj/n`, outer for even j and scaled by `inner_radius` for odd j. Angles are computed in f64 and the points cast to f32.
  - `points_path`: fewer than 2 vertices → empty `Path`. Segment Vi→Vj is `L` when both are straight, else `C c1 c2 Vj`, where `c1 = Vi + out` if Vi is cubic (else Vi) and `c2 = Vj + in` if Vj is cubic (else Vj). `closed` adds the closing segment only when it is cubic, then `Z`.

- [ ] **Step 1: Write failing tests** in `shapes.rs`; helper `dump(p) = debug_dump(&[Command::DefinePath { id: 1, path: p }])`.
  - `rect_without_radius_is_path_rect`: `rect(100., 50., 0.) == Path::rect(100., 50.)`.
  - `rounded_rect_points`: `dump(rect(100., 50., 10.)) == "DEFINE_PATH 1 M -40.000 -25.000 L 40.000 -25.000 C 45.523 -25.000 50.000 -20.523 50.000 -15.000 L 50.000 15.000 C 50.000 20.523 45.523 25.000 40.000 25.000 L -40.000 25.000 C -45.523 25.000 -50.000 20.523 -50.000 15.000 L -50.000 -15.000 C -50.000 -20.523 -45.523 -25.000 -40.000 -25.000 Z\n"`.
  - `rect_radius_clamps_to_half_side`: `dump(rect(100., 50., 100.))` starts with `"DEFINE_PATH 1 M -25.000 -25.000 L 25.000 -25.000 C"`.
  - `ellipse_points`: `dump(ellipse(100., 50.)) == "DEFINE_PATH 1 M 0.000 -25.000 C 27.614 -25.000 50.000 -13.807 50.000 0.000 C 50.000 13.807 27.614 25.000 0.000 25.000 C -27.614 25.000 -50.000 13.807 -50.000 0.000 C -50.000 -13.807 -27.614 -25.000 0.000 -25.000 Z\n"`.
  - `polygon_triangle`: `dump(polygon(100., 100., 3, 0.)) == "DEFINE_PATH 1 M 0.000 -50.000 L 43.301 25.000 L -43.301 25.000 Z\n"`; `polygon(100., 100., 1, 0.) == polygon(100., 100., 3, 0.)`.
  - `polygon_pentagon_vertices`: points of `polygon(100., 100., 5, 0.)` within 1e-3 of `(0,-50) (47.553,-15.451) (29.389,40.451) (-29.389,40.451) (-47.553,-15.451)`.
  - `star_vertices`: `star(100., 100., 5, 0.5, 0.)` has 10 points; the first four are within 1e-3 of `(0,-50) (14.695,-20.225) (47.553,-15.451) (23.776,7.725)`.
  - `rounded_polygon_is_cubic_per_corner`: `polygon(100., 100., 6, 4.)` verbs = `M` + 6 × `L C` + `Z` (the closing pair is `L A0 C`).
  - `points_path_mixed`: vertices `(0,0) straight`, `(100,0) cubic in (-30,0) out (0,30)`, `(100,100) straight`; open → `"DEFINE_PATH 1 M 0.000 0.000 C 0.000 0.000 70.000 0.000 100.000 0.000 C 100.000 30.000 100.000 100.000 100.000 100.000\n"`; closed → the same text + `" Z"` before `\n`; one vertex → `verbs.is_empty()`.
- [ ] **Step 2:** `cargo test -p vbie-runtime geom` → FAIL.
- [ ] **Step 3: Implement** per the rules (`#[allow(dead_code)]` on the module until Task 7 uses it, removed there).
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt → PASS.
- [ ] **Step 5: Commit** `feat(runtime): generate rect, ellipse, polygon, star and points-path geometry` (+ Co-Authored-By line).

---

### Task 5: Path measure, TrimPath, Dash

**Files:**
- Create: `core/crates/vbie-runtime/src/geom/{measure.rs, trim.rs, dash.rs}`

**Interfaces:**
- Consumes: `vbie_draw::{Path, Verb}`; `vbie_schema::TrimMode`.
- Produces (`pub(crate)`):
  - `const FLATTEN_TOLERANCE: f32 = 0.1;` `const MAX_DASHES: usize = 10_000;`
  - `struct Contour` with `fn length(&self) -> f32` and `fn extract(&self, from: f32, to: f32, out: &mut Path, continue_subpath: bool)`; `fn measure(path: &Path) -> Vec<Contour>`
  - `fn trim(path: &Path, start: f32, end: f32, offset: f32, mode: TrimMode) -> Path`
  - `fn dash(path: &Path, lengths: &[f32], offset: f32) -> Path`
- Rules:
  - Measure: each `M` starts a contour. A `Z` adds the closing line from the last point to the first when it has non-zero length. Contours with zero length are dropped. A cubic is flattened into `N = clamp(ceil(sqrt(0.75 · M / FLATTEN_TOLERANCE)), 1, 100)` uniform-t chords, where `M = max(|P0−2P1+P2|, |P1−2P2+P3|)` (Wang). Its length is the chord sum, and a cumulative `(t, length)` table is kept.
  - Extract: lines are cut by linear interpolation. Cubics are cut at the `t` found in the table (linear between table entries) with de Casteljau, so the output stays cubic. `from ≤ 0 && to ≥ length` copies the contour verbatim, including `Z`. Otherwise the output is open (no `Z`). `continue_subpath` omits the initial `M`.
  - Trim: `a = clamp(start,0,1)`, `b = clamp(end,0,1)`, swapped if `a > b`. If `b − a ≥ 1`, return the input unchanged. If `a == b`, return an empty `Path`. Then `a += offset`, `b += offset`, and both are shifted by `−floor(a)`. The ranges are `[a, min(b,1)]`, plus `[0, b−1]` when `b > 1`. `sequential`: the ranges are fractions of the summed length of all contours in order. `synchronized`: they apply to each contour. The wrapped part of a closed contour continues the same subpath (no `M`); on an open contour it starts a new `M`.
  - Dash: negative lengths count as 0; an odd count is repeated twice; `sum ≤ 0` → input unchanged. If `Σ ceil(contour length / sum) × (pattern length / 2) > MAX_DASHES` → input unchanged. Per contour the pattern restarts at phase `(offset mod sum + sum) mod sum`. Even indices are drawn, odd are gaps, and zero-length dashes are skipped.

- [ ] **Step 1: Write failing tests** (dumps compared with the Task 4 `dump` helper; `line(x0,y0,x1,y1)` builds `M L`)
  - measure `line_and_rect_lengths`: `line(0,0,100,0)` → one contour, length 100; `Path::rect(100.,50.)` → one closed contour, length 300.
  - measure `quarter_circle_length`: `M 100 0 C 100 55.228 55.228 100 0 100` → `|length − 157.08| < 0.1`.
  - trim `trim_line_middle`: `trim(line(0,0,100,0), 0.25, 0.75, 0., Sequential)` dumps `M 25.000 0.000 L 75.000 0.000`; `trim_swaps_start_end`: `(0.75, 0.25)` → same.
  - trim `trim_full_returns_input` (rect, 0..1 → equal) and `trim_empty` (0.5..0.5 → `verbs.is_empty()`).
  - trim `trim_rect_offset_wraps_on_closed`: `trim(Path::rect(100.,50.), 0., 0.5, 0.9, Sequential)` dumps `M -50.000 5.000 L -50.000 -25.000 L 50.000 -25.000 L 50.000 -5.000`.
  - trim `trim_open_wrap_starts_new_subpath`: `trim(line(0,0,100,0), 0., 0.5, 0.75, Sequential)` dumps `M 75.000 0.000 L 100.000 0.000 M 0.000 0.000 L 25.000 0.000`.
  - trim `trim_modes`: two contours `line(0,0,100,0)` + `line(0,10,50,10)`, `0..0.5`: Sequential → `M 0.000 0.000 L 75.000 0.000`; Synchronized → `M 0.000 0.000 L 50.000 0.000 M 0.000 10.000 L 25.000 10.000`.
  - trim `trim_cubic_stays_cubic`: quarter circle, `0..0.5` → verbs `[Move, Cubic]`, last point within 0.05 of `(70.711, 70.711)`.
  - dash `dash_line`: `dash(line(0,0,100,0), &[10.,5.], 0.)` → 7 subpaths, dump starts `M 0.000 0.000 L 10.000 0.000 M 15.000 0.000 L 25.000 0.000` and ends `M 90.000 0.000 L 100.000 0.000`.
  - dash `dash_offset`: offset 5 → starts `M 0.000 0.000 L 5.000 0.000 M 10.000 0.000 L 20.000 0.000`; offset −10 equals offset 5.
  - dash `dash_odd_pattern_repeats`: `&[10.]` → 5 subpaths, the last `M 80.000 0.000 L 90.000 0.000`.
  - dash `dash_zero_sum_returns_input`: `&[0., 0.]` and `&[]` → input unchanged; `&[-5., 10.]` → no dash drawn (empty path).
  - Review Focus: `dash_too_many_returns_input`: `dash(line(0,0,10000,0), &[0.001, 0.001], 0.)` → equals the input.
- [ ] **Step 2:** `cargo test -p vbie-runtime geom` → FAIL.
- [ ] **Step 3: Implement** per the rules (f32 is fine here: only `sqrt` and arithmetic).
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt → PASS.
- [ ] **Step 5: Commit** `feat(runtime): measure paths and compute trim and dash in the core` (+ Co-Authored-By line).

---

### Task 6: Elastic and Spring interpolators, color lerp, typed keyframes, speed

**Files:**
- Create: `core/crates/vbie-runtime/src/animation/{elastic.rs, spring.rs, color.rs}`
- Modify: `core/crates/vbie-runtime/src/animation/{mod.rs, keyed.rs}`, `src/file.rs` (interpolator types, speed, `Target`), `src/instance.rs` (flat `floats: Vec<f32>`, `dt × speed`), `src/model/artboard.rs`

**Interfaces:**
- Produces (`vbie_runtime::animation`):
  - `pub struct Elastic`; `Elastic::new(amplitude: f32, period: f32, easing: vbie_schema::Easing) -> Elastic`; `impl Interpolator`.
  - `pub struct Spring`; `Spring::new(mass: f32, stiffness: f32, damping: f32) -> Spring`; `impl Interpolator`.
  - `pub fn lerp_color(a: u32, b: u32, p: f32) -> u32`.
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub enum KeyValue { Float(f32), Color(u32) }`; `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Target { Float(usize), Color(usize) }`.
  - `pub struct Keyframe { pub time: f32, pub value: KeyValue, pub interp: Option<Arc<dyn Interpolator + Send + Sync>> }`.
  - `pub struct KeyedProperty { pub target: Target, pub keyframes: Vec<Keyframe> }`; `KeyedProperty::new(target: Target, keyframes: Vec<Keyframe>) -> Self` (drops keyframes whose kind differs from the target's, then sorts by time); `fn sample(&self, time: f32) -> Option<KeyValue>` (`None` when empty; same segment/hold rules as today; colors via `lerp_color`).
  - `AnimationDef.speed: f32`. In this task `Target::Float(shape_index * 5 + slot)` indexes the flattened per-shape values; Task 7 replaces this with slots.
- Formulas (all in f64, result cast to f32; every `transform` returns 0 for `t ≤ 0` and 1 for `t ≥ 1`):
  - Elastic: `a = max(amplitude, 1)`, `p = period` if finite and > 0, else 0.3, `s = p/(2π)·asin(1/a)`. `out(t) = a·2^(−10t)·sin((t−s)·2π/p) + 1`; `in(t) = 1 − out(1−t)`; `inOut(t) = 0.5·in(2t)` for `t < 0.5`, else `0.5 + 0.5·out(2t−1)`.
  - Spring (from 0 to 1, starting at rest, τ = t): if `!(mass > 0 && stiffness > 0)` (or not finite) → linear `t`. `c = max(damping, 0)`, `ω0 = √(k/m)`, `ζ = c / (2√(k·m))`. If `|ζ−1| < 1e-6`: `x = 1 − e^(−ω0τ)(1 + ω0τ)`. If `ζ < 1`: `ωd = ω0√(1−ζ²)`, `x = 1 − e^(−ζω0τ)(cos ωdτ + (ζω0/ωd) sin ωdτ)`. If `ζ > 1`: `r1,2 = −ω0(ζ ∓ √(ζ²−1))`, `x = 1 − (r2·e^(r1τ) − r1·e^(r2τ)) / (r2 − r1)`.
  - `lerp_color`: per channel A, R, G, B in straight sRGB: `clamp(round_half_away(a + (b − a)·p), 0, 255)`.

- [ ] **Step 1: Write failing tests** (tolerance 1e-4 unless exact)
  - `elastic_values` (a=1, p=0.3): out `0.25 → 0.911612`, `0.5 → 1.015625`, `0.75 → 1.005524`; in `0.5 → −0.015625`, `0.75 → 0.088388`; inOut `0.25 → −0.0078125`, `0.5 → 0.5`, `0.75 → 1.0078125`; a=2, p=0.4 out `0.1 → 1.866025`, `0.5 → 1.054127`.
  - `elastic_endpoints_and_degenerate`: `transform(0) == 0`, `transform(1) == 1` for all three easings; amplitude 0.5 equals amplitude 1; period 0 equals period 0.3.
  - `spring_values`: (1,100,10) `0.1 → 0.3403`, `0.25 → 1.02336`, `0.5 → 1.074591`; (1,100,20) `0.25 → 0.712703`, `0.5 → 0.959572`; (1,100,40) `0.5 → 0.717829`.
  - `spring_degenerate`: mass 0 → `transform(0.3) == 0.3`; stiffness −1 → `0.3`; damping −5 gives the same value as damping 0, and it is finite; endpoints 0/1.
  - `lerp_color_values`: `(0xff000000, 0xffffffff, 0.5) → 0xff808080`; `(0x00ff0000, 0xffff0000, 0.25) → 0x40ff0000`; `(0xff000000, 0xff0000ff, 1.5) → 0xff0000ff`; `p = −0.5 → 0xff000000`.
  - keyed: existing tests ported to `KeyValue::Float` (`sample(0.5) == Some(KeyValue::Float(100.0))`, …); `sample_color`: `0xff000000 → 0xffffffff` at 0.5 → `Some(KeyValue::Color(0xff808080))`; `mismatched_kinds_are_dropped`: `Target::Float(0)` with one Color keyframe → `keyframes.is_empty()`, `sample(0.) == None`.
  - instance `speed_scales_time`: bounce with `"speed": 2` on the Animation, advanced 0.25 → its draw bytes equal plain bounce advanced 0.5.
  - instance `interpolator_types_load`: one Shape whose `x` goes 0 → 100 over 1 s; with `interp` = `ElasticInterpolator {}` (defaults), x at 0.5 is `101.5625 ± 1e-3`; with `SpringInterpolator {}`, `107.4591 ± 1e-3`; with `HoldInterpolator`, `0`.
- [ ] **Step 2:** `cargo test -p vbie-runtime` → FAIL.
- [ ] **Step 3: Implement.** `file.rs` maps the new interpolator types into the existing `interps` map and reads `speed`; `Instance::advance` calls `player.advance(dt * speed)`.
- [ ] **Step 4:** `cargo test --workspace` (bounce goldens unchanged), clippy, fmt → PASS.
- [ ] **Step 5: Commit** `feat(runtime): add elastic and spring easing, color keys and animation speed` (+ Co-Authored-By line).

---

### Task 7: Scene graph, slots, origin, opacity layers, blend; golden harness

**Files:**
- Create: `core/crates/vbie-runtime/src/build/{mod.rs, slots.rs, scene.rs, anim.rs}`, `src/model/{scene.rs, paint.rs, path.rs}`, `src/emit.rs`, `core/crates/vbie-runtime/tests/scene.rs`, `fixtures/groups.vbie.json`, `fixtures/golden/groups/*`, `fixtures/golden/bounce/s*.{bin,txt}` (generated)
- Modify: `src/file.rs` (thin: `File { artboards, assets }` + API), `src/instance.rs`, `src/model/{mod.rs, artboard.rs}`, `tests/golden.rs`
- Delete: `src/model/shape.rs`

**Interfaces:**
- Consumes: Task 4 `geom::rect`; Task 6 `Target`, `KeyValue`, `KeyedProperty`; `vbie_draw::{BlendMode, FillRule, Encoder}`; `vbie_schema::{types, props, BlendMode as SchemaBlend}`.
- Produces (crate-internal, extended by Tasks 8–10):
  - `build::slots::Slots { pub floats: Vec<f32>, pub colors: Vec<u32>, .. }` with `fn float(&mut self, o: &Object, key: u16) -> usize`, `fn color(&mut self, o: &Object, key: u16) -> usize` (allocate on first read, seeded with the stored value or the registry default) and `fn target(&self, id: u32, key: u32) -> Option<Target>`. One `Slots` per artboard. Only properties the model reads get a slot, so every float/color property the runtime uses is animatable and nothing else is.
  - `model::scene::{TransformSlots { x, y, rotation, scale_x, scale_y, origin_x, origin_y, opacity: usize }, NodeDef { transform: TransformSlots, clips: Vec<ClipDef>, children: Vec<usize>, drawables: u32, kind: NodeKind }, NodeKind { Group, Shape(ShapeDef) }, ShapeDef { path: usize, blend: BlendMode, paints: Vec<PaintDef> }}`
  - `model::paint::{PaintDef { kind: PaintKind, source: PaintSource }, PaintKind::Fill(FillRule), PaintSource { None, Solid(usize) }}` (color slot)
  - `model::path::{PathDef { id: u32, source: PathSource, inputs: Vec<usize> }, PathSource::Geometry(Vec<GeomDef>), GeomDef::Rect { w: usize, h: usize, r: usize }}`; `fn generate(def: &PathDef, floats: &[f32], done: &[Path]) -> Path` (concatenates geometry in order).
  - `ArtboardDef { name, width, height, roots: Vec<usize>, clips: Vec<ClipDef>, nodes: Vec<NodeDef>, paths: Vec<PathDef>, slots: Slots, animations: Vec<AnimationDef> }` (`ClipDef` declared empty here and filled in Task 9).
  - `fn local_matrix(v: &[f32], t: &TransformSlots) -> Mat2D` (Call 11).
  - `emit::draw_scene(board: &ArtboardDef, floats: &[f32], colors: &[u32], paths: &[Path], out: &mut Encoder)` — the frame structure from "Contracts" from `SAVE` on (path/image sections stay in `Instance::draw`).
  - Public API unchanged: `File::{from_bytes, from_json, artboard_size, artboard_names}`, `Instance::{new, advance, draw, invalidate_paths}`.
- Build rules: the tree is Artboard → Group/Shape children in file order. A Shape's path = its geometry children in file order (only Rect in this task). Path ids follow Call 8. Drawables follow Call 10. A KeyedProperty resolves `Slots::target(objectId, property)`, and the result is ignored when `None` or when its kind does not match (Call 19). `KeyframeColor` keys load as `KeyValue::Color(colorValue)`.

- [ ] **Step 1: Write failing tests** (`tests/scene.rs`; helper `frame(json, t) -> String` = debug text of the first draw of a fresh instance advanced by `t`, view = artboard size, `Fit::Contain`)
  - `local_matrix_with_origin` (unit): x 100, y 0, rotation 0, origin (10, 0) → `tx == 90.0`; rotation π/2, origin (10, 0) → `(tx, ty)` within 1e-4 of `(100, −10)`; origin (0, 0) → bit-equal to `Mat2D::from_trs`.
  - `nested_groups_concat_transforms`: Artboard ← Group(x 10) ← Group(y 20) ← Shape(Rect 10×10, Fill #FF112233) → text after the fit is `SAVE / TRANSFORM 1.000 0.000 0.000 1.000 10.000 0.000 / SAVE / TRANSFORM 1.000 0.000 0.000 1.000 0.000 20.000 / SAVE / TRANSFORM 1.000 0.000 0.000 1.000 0.000 0.000 / FILL_SOLID 1 0xff112233 nonzero`, then four `RESTORE` lines (shape, two groups, fit).
  - `single_drawable_opacity_folds`: Group opacity 0.5 ← Shape with Fill #FF3B5BDB → contains `FILL_SOLID 1 0x803b5bdb nonzero`, no `LAYER_BEGIN`.
  - `multi_drawable_opacity_layers`: Group opacity 0.5 ← two filled Shapes → `LAYER_BEGIN 0.500 normal`, both fills keep alpha `ff`, `LAYER_END` before the group's `RESTORE`.
  - `blend_mode_opens_layer`: Shape `blendMode: "multiply"`, opacity 0.5, one fill #FF3B5BDB → `LAYER_BEGIN 0.500 multiply` and `FILL_SOLID 1 0xff3b5bdb nonzero`.
  - `nested_fold_multiplies`: Group 0.5 ← Group 0.5 ← one fill #FF000000 → `FILL_SOLID 1 0x40000000 nonzero`.
  - `zero_opacity_skips_subtree`: Group opacity 0 → no `SAVE` for it, no fill; the path section still defines its path.
  - `opacity_is_animatable`: KeyedProperty `opacity` on the Group 0 → 1 over 1 s; at t 0.5 the single fill is `0x80…`.
  - `color_keyframes_animate_fill`: KeyframeColor on SolidColor `color` #FF000000 → #FFFFFFFF; at 0.5 → `FILL_SOLID 1 0xff808080 nonzero`.
  - `mismatched_key_kind_is_ignored`: a float `Keyframe` on `color` → frame equals the unanimated frame.
  - `path_ids_are_one_per_shape_in_tree_order` (replaces `path_ids_are_sequential_per_artboard`): the old JSON → define ids `[1, 2]`; artboard B's first command is `DefinePath { id: 1, .. }`.
  - `draw_enums_match_registry` (unit): for every value v of `vbie_schema::BlendMode`, `vbie_draw::BlendMode::from_u8(v as u8)` is `Some` with the same discriminant; same for `StrokeCap`, `StrokeJoin`, `ImageMime`, `FillRule`.
  - `tests/golden.rs` (rewritten): `const FIXTURES: &[&str] = &["bounce", "groups"]` and `const TIMES: [f32; 4] = [0.0, 0.25, 0.5, 1.0]`. `fixtures_match_goldens` writes or compares `t####` (fresh instance per time) and `s####` (one instance drawn at each time in order, advanced by the deltas). `binary_draws_like_json`: `write_binary(read_json(f))` gives the same bytes for every frame. `fixtures_are_canonical`: `write_json(read_json(text)) == text`. Bounce `t####` must stay byte-identical (the harness never rewrites a golden without the env var).
- [ ] **Step 2: Write `fixtures/groups.vbie.json`** (canonical; check with `cargo run -p vbie-cli -- convert ../fixtures/groups.vbie.json ../fixtures/groups.vbie.json`). Coverage: two-level nested Groups with origin and animated rotation; a Group (opacity 0.5) holding two filled Shapes (layer); a Group (opacity 0.5) holding one Shape (fold); a Shape with `blendMode: "screen"`; a Group whose opacity is keyed 1 → 0 (skipped at t 1); a KeyframeColor on a SolidColor. Animation 1 s, oneShot.
- [ ] **Step 3:** `cargo test -p vbie-runtime` → FAIL.
- [ ] **Step 4: Implement** the build modules, model, `emit.rs` and the instance (`floats`/`colors` copied from the artboard's `Slots`; paths generated from base values at `Instance::new`, static until Task 10). Then `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`, read `groups/t0500.txt` against the frame structure, commit the files.
- [ ] **Step 5: Verify**
  - `cargo test --workspace` → PASS without the env var; `git status --porcelain ../fixtures/golden/bounce/t*` → empty.
  - clippy, fmt; `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --fail-under-lines 90` → PASS.
  - `scripts/build-wasm.sh && pnpm --filter @vbie/web test` → PASS (bounce still replays).
- [ ] **Step 6: Commit** `feat(runtime): scene graph with groups, origin, opacity layers and blend modes` (+ Co-Authored-By line).

---

### Task 8: All shapes, strokes and gradients

**Files:**
- Modify: `core/crates/vbie-runtime/src/build/scene.rs`, `src/model/{paint.rs, path.rs}`, `src/emit.rs`, `tests/golden.rs` (add `"shapes", "paint"`)
- Create: `core/crates/vbie-runtime/tests/paint.rs`, `fixtures/{shapes,paint}.vbie.json`, `fixtures/golden/{shapes,paint}/*` (generated)

**Interfaces:**
- Consumes: Task 4 generators; Task 7 model and `Slots`.
- Produces:
  - `GeomDef::{Ellipse { w, h }, Polygon { w, h, r, points: u32 }, Star { w, h, r, inner, points: u32 }, Points { closed: bool, vertices: Vec<VertexDef> }}`; `VertexDef { cubic: bool, x, y, in_x, in_y, out_x, out_y: usize }` (Vertex children in file order).
  - `PaintKind::Stroke { path: usize, thickness: usize, miter_limit: usize, cap: StrokeCap, join: StrokeJoin }` (`path` = the shape path for now; Task 10 points it at the effect path).
  - `PaintSource::{Linear { start: [usize; 2], end: [usize; 2], stops: Vec<StopDef> }, Radial { center: [usize; 2], radius: usize, stops: Vec<StopDef> }}`, `StopDef { color: usize, position: usize }`.
  - `emit::resolve_paint(src: &PaintSource, floats: &[f32], colors: &[u32], factor: f32) -> Option<vbie_draw::Paint>` — applies Call 13 and alpha folding; `None` = skip the op.
- Rules: the last paint child (SolidColor or gradient) of a Fill or Stroke wins, and none at all → `PaintSource::None` (FILL_SOLID / STROKE solid with argb 0, as in P0). A stroke with `thickness ≤ 0` is skipped. Paints are emitted in file order.

- [ ] **Step 1: Write failing tests** (`tests/paint.rs`, same `frame` helper as Task 7)
  - `shape_concatenates_geometry_children`: Shape ← Rect 10×10 + Ellipse 4×4 → one `DEFINE_PATH 1` with verbs `M L L L Z M C C C C Z`.
  - `stroke_emits_style_and_paint`: Stroke `thickness 3, cap round, join bevel` + SolidColor #FF112233 → `STROKE 1 3.000 round bevel 4.000 solid 0xff112233`.
  - `fill_and_stroke_follow_file_order`: Stroke before Fill in the file → `STROKE` line precedes `FILL_SOLID`.
  - `gradient_normalization`: Linear (0,0)→(10,0) with stops in file order (position 1, #FF0000FF), (−0.5, #FFFF0000), (0.5, #FF00FF00) → `FILL_LINEAR 1 nonzero 0.000 0.000 10.000 0.000 0.000 0xffff0000 0.500 0xff00ff00 1.000 0xff0000ff`; a single stop #FF00FF00 → `FILL_SOLID 1 0xff00ff00 nonzero`; zero stops → no paint op; the same three stops on Linear (5,5)→(5,5) → `FILL_SOLID 1 0xff0000ff nonzero`; on a Radial with radius 0 → the same; on a Stroke the same rules give `solid 0xff0000ff`.
  - `opacity_folds_into_gradient_stops`: Group opacity 0.5 ← one linear fill with stops #FFFF0000, #800000FF → stops `0x80ff0000`, `0x400000ff`.
  - `zero_thickness_stroke_is_skipped`: no `STROKE` line, still counted as a drawable (a Group of opacity 0.5 holding it and a fill opens a layer).
  - `paint_last_child_wins`: Fill with SolidColor then LinearGradient → `FILL_LINEAR`.
  - `polygon_points_below_three_clamp`: a Polygon with `points: 2` defines a path with verbs `M L L Z`.
- [ ] **Step 2: Write fixtures.** `shapes`: Rect with cornerRadius 12, Ellipse, Polygon (6, cornerRadius 4), Star (5, innerRadius 0.4), an open PointsPath (straight + cubic), a closed PointsPath, a Shape with Rect + Ellipse and an `evenodd` fill (hole); static. `paint`: strokes with each cap and join plus miterLimit 10; a 3-stop unsorted linear fill, a radial fill, a gradient stroke, a 1-stop gradient, a degenerate linear, a zero-thickness stroke, a Fill without paint, a GradientStop color keyed by KeyframeColor and a keyed `endX`. Both canonical.
- [ ] **Step 3:** `cargo test -p vbie-runtime` → FAIL.
- [ ] **Step 4: Implement**; regenerate goldens for `shapes` and `paint` only (`VBIE_UPDATE_GOLDEN=1 …`); `git status` shows no change to `bounce/` or `groups/`.
- [ ] **Step 5: Verify** `cargo test --workspace`, clippy, fmt, coverage command from Task 7 → PASS.
- [ ] **Step 6: Commit** `feat(runtime): draw every P1 shape, stroke and gradient` (+ Co-Authored-By line).

---

### Task 9: Clip paths and images

**Files:**
- Modify: `core/crates/vbie-draw/src/mat2d.rs`, `core/crates/vbie-runtime/src/{build/scene.rs, model/scene.rs, emit.rs, instance.rs, file.rs}`, `tests/golden.rs` (add `"clip", "images"`)
- Create: `core/crates/vbie-runtime/tests/clip.rs`, `fixtures/{clip,images}.vbie.json`, `fixtures/golden/{clip,images}/*` (generated)

**Interfaces:**
- Consumes: Tasks 2–3 encoder methods; Task 7 tree.
- Produces:
  - `Mat2D::invert(self) -> Option<Mat2D>` — computed in f64. `None` when the determinant is 0 or any result is non-finite as f32.
  - `ClipDef { source_node: usize, path: usize, rule: FillRule }` (Call 12); `NodeKind::Image { image_id: u32, width: usize, height: usize }`.
  - `File.assets: Vec<(vbie_draw::ImageMime, Vec<u8>)>` (index + 1 = image id); `ArtboardDef.images: Vec<u32>` (referenced ids, ascending).
  - `emit::world_transforms(board: &ArtboardDef, floats: &[f32]) -> Vec<Mat2D>` (artboard space, fit excluded, one per node).
  - `Instance::invalidate_paths` doc: "Forces the next `draw` to resend every `DEFINE_PATH` and `DEFINE_IMAGE`."

- [ ] **Step 1: Write failing tests** (`tests/clip.rs`, plus `mat2d.rs` units)
  - `invert_round_trips`: `m = from_trs(10., 20., 0.5, 2., 3.)` → `(m * m.invert().unwrap()).0` within 1e-5 of identity; `from_trs(0., 0., 0., 0., 1.).invert() == None`.
  - `clip_path_uses_relative_matrix`: Artboard ← Shape S (x 50, Rect 20×20, no paint) and Group G (x 10) ← ClipPath(sourceId S) + filled Shape → G emits `TRANSFORM … 10.000 0.000` then `CLIP_PATH 1 nonzero 1.000 0.000 0.000 1.000 40.000 0.000` before its child's `SAVE`; S emits no paint op.
  - `artboard_clip_follows_fit`: a ClipPath under the Artboard → `CLIP_PATH` right after the fit `TRANSFORM`, matrix = the source's local matrix.
  - Review Focus: `clip_with_singular_world_skips_subtree`: G with `scaleX` keyed 1 → 0 over 1 s; at t 1 G emits nothing (no SAVE, no CLIP_PATH), and no draw-list float is NaN or infinite at any t in {0, 0.5, 1}.
  - `clip_to_empty_source_skips_subtree`: source PointsPath with 1 vertex → clipped subtree absent.
  - `clip_source_in_other_artboard_is_ignored`: subtree drawn without `CLIP_PATH`.
  - `multiple_clips_intersect`: two ClipPath children → two `CLIP_PATH` lines in file order, `evenodd` kept.
  - `image_defined_once_and_drawn`: ImageAsset (`bytes` = `[0x89, 0x50, 0x4e, 0x47]`, png; the core never decodes) + Image (width 40, height 20, opacity 0.5 under a Group of opacity 0.5 with one drawable) → first draw has `DEFINE_IMAGE 1 png 4` after the path section and `IMAGE 1 -20.000 -10.000 40.000 20.000 0.250`; the second draw has no `DEFINE_IMAGE`; after `invalidate_paths()` it is sent again.
  - `image_ids_follow_asset_file_order`: two assets, the Image references the second → `DEFINE_IMAGE 2 …` only, `IMAGE 2 …`.
  - `image_with_other_drawable_layers`: Group opacity 0.5 ← Image + filled Shape → `LAYER_BEGIN 0.500 normal`, `IMAGE … 1.000`.
- [ ] **Step 2: Write fixtures.** `clip`: a Group clipped by a sibling paint-less Shape whose `x` is keyed (the relative matrix changes over time), an artboard-level clip, a Shape clipping itself, an `evenodd` clip. `images`: a valid 2×2 RGBA PNG (generate the bytes once with any tool, base64 in JSON) drawn alone with opacity 0.5 (fold), and inside a Group with a Shape (layer), and with Image `width` keyed.
- [ ] **Step 3:** `cargo test -p vbie-runtime -p vbie-draw` → FAIL.
- [ ] **Step 4: Implement**; regenerate goldens for `clip` and `images` only.
- [ ] **Step 5: Verify** `cargo test --workspace`, clippy, fmt, coverage → PASS.
- [ ] **Step 6: Commit** `feat(runtime): clip paths with relative matrices and images` (+ Co-Authored-By line).

---

### Task 10: Animated geometry, path effects, UPDATE_PATH / FREE_PATH

**Files:**
- Modify: `core/crates/vbie-runtime/src/{build/scene.rs, model/path.rs, instance.rs, emit.rs}`, `src/instance.rs` tests (replace `unanimated_property_is_ignored`), `tests/golden.rs` (add `"effects", "animation"`)
- Create: `core/crates/vbie-runtime/tests/effects.rs`, `fixtures/{effects,animation}.vbie.json`, `fixtures/golden/{effects,animation}/*` (generated)

**Interfaces:**
- Consumes: Task 5 `trim`, `dash`; Tasks 7–8 model.
- Produces:
  - `PathSource::Effect { base: usize, trim: Option<TrimDef>, dash: Option<DashDef> }`; `TrimDef { start: usize, end: usize, offset: usize, mode: TrimMode }`; `DashDef { offset: usize, lengths: Vec<usize> }`. `PathDef.inputs` = every float slot the generator reads (for an effect path: the base path's inputs plus its own).
  - Instance state, one entry per path: `paths: Vec<Path>` (current geometry), `defined: Vec<bool>` (the platform holds this id), `dirty: Vec<bool>` (changed since the last draw), `dynamic: Vec<bool>` (set in `Instance::new`: the path's inputs intersect the slots keyed by the active animation). `apply_animation` regenerates the dynamic paths in id order (effects after their base, guaranteed by Call 8) and sets `dirty` when the new path `!=` the old one.
  - Path section per Call 14, in id order: empty and defined → `FREE_PATH`, `defined = false`; non-empty and not defined → `DEFINE_PATH`, `defined = true`; defined and dirty → `UPDATE_PATH`; then `dirty = false`. A draw that returns early (zero view) leaves the flags untouched. `invalidate_paths` sets every `defined = false`, so the next draw DEFINEs the current geometry.

- [ ] **Step 1: Write failing tests** (`tests/effects.rs`; helper `frames(json, &[dt])` = debug text of successive draws of one instance)
  - `animated_width_emits_update_path`: Rect width 100 → 200 over 1 s (height 50); frames `[0, 0.5]`: frame 1 has `DEFINE_PATH 1 M -50.000 …`; frame 2 has exactly `UPDATE_PATH 1 M -75.000 -25.000 L 75.000 -25.000 L 75.000 25.000 L -75.000 25.000 Z` and no `DEFINE_PATH`.
  - `unchanged_dynamic_path_emits_nothing`: frames `[0, 0]` → frame 2 has no path command.
  - `static_paths_never_update`: bounce frames `[0, 0.25, 0.25]` → only frame 1 has a path command.
  - `invalidate_sends_define_with_current_geometry`: after `[0, 0.5]` + `invalidate_paths()` → `DEFINE_PATH 1 M -75.000 …`, no `UPDATE_PATH`.
  - `effect_path_ids_follow_tree_order`: Shape A (Stroke + Dash) then Shape B → defines `1` (A), `2` (A's dashed stroke), `3` (B); `STROKE 2 …`, A's fill (if any) uses `1`.
  - `trim_and_dash_are_emitted_as_geometry`: line PointsPath 0→100, Stroke + TrimPath 0.25..0.75 → `DEFINE_PATH 2 M 25.000 0.000 L 75.000 0.000`; + Dash `[10, 5]` → the trimmed path dashed (`M 25.000 0.000 L 35.000 0.000 M 40.000 0.000 …`).
  - Review Focus: `trim_to_empty_frees_then_redefines`: TrimPath `end` keyed 1 → 0 → 1 at times 0, 0.5, 1 (start 0); frames `[0, 0.5, 0.5]`: frame 1 `DEFINE_PATH 2 …` + `STROKE 2`; frame 2 `FREE_PATH 2`, no `STROKE`, no zero-verb path command; frame 3 `DEFINE_PATH 2 …` + `STROKE 2`.
  - `vertex_morph_updates_points_path`: Vertex `x` keyed 0 → 100 → frame 2 `UPDATE_PATH 1` with the moved point.
  - `keyed_rect_width_changes_path` (replaces `unanimated_property_is_ignored`): bounce + keyed `width` 1 → 99 → frame at 0.5 contains `DEFINE_PATH 1 M -25.000 -25.000` and differs from plain bounce.
  - `non_animatable_property_is_ignored`: KeyedProperty `points` on a Polygon → frames equal the unanimated ones.
- [ ] **Step 2: Write fixtures.** `effects`: a two-contour path with a sequential trim, the same path with a synchronized trim, a trim whose `offset` is keyed across the wrap, a Dash with 2 DashSegments and keyed `offset`, and a TrimPath whose `end` reaches `start` at t 0.5 (so `s0500` has `FREE_PATH` and `s1000` has `DEFINE_PATH`). `animation`: Animation `speed 2`, `loop`; x/y keyed with Hold, Cubic, Elastic (all three easings) and Spring; a PointsPath vertex morph; Rect width keyed; color keyed.
- [ ] **Step 3:** `cargo test -p vbie-runtime` → FAIL.
- [ ] **Step 4: Implement**; regenerate goldens for `effects` and `animation` only; `git status` shows no change to earlier fixture goldens.
- [ ] **Step 5: Verify** `cargo test --workspace`, clippy, fmt, coverage → PASS; `cargo build -p vbie-ffi --release`, then in `runtimes/flutter` `VBIE_FFI_LIB=$PWD/../../core/target/release/libvbie_ffi.dylib fvm flutter test` → PASS (bounce unchanged).
- [ ] **Step 6: Commit** `feat(runtime): animate geometry and path effects with UPDATE_PATH and FREE_PATH` (+ Co-Authored-By line).

---

### Task 11: Kitchen sink, CLI round trip, CI, ADR-0004, docs

**Files:**
- Create: `fixtures/kitchen-sink.vbie.json`, `fixtures/kitchen-sink.vbie` (via CLI), `fixtures/golden/kitchen-sink/*` (generated), `docs/adr/0004-draw-list-v1.md`
- Modify: `core/crates/vbie-runtime/tests/golden.rs` (add `"kitchen-sink"`), `core/crates/vbie-cli/tests/cli.rs`, `.github/workflows/ci.yml`, `AGENTS.md`, `core/AGENTS.md`

**Interfaces:**
- Consumes: everything above; `vbie` CLI (`validate`, `convert`, `dump`).
- Produces: the fixture set P1c replays: `bounce, groups, shapes, paint, clip, images, effects, animation, kitchen-sink`, each with `t/s{0000,0250,0500,1000}.{bin,txt}`, plus `fixtures/golden/contract/drawlist.*`.

- [ ] **Step 1: Write `fixtures/kitchen-sink.vbie.json`**: one artboard using every P1b type and every enum value at least once (all blend modes on Shapes, every cap/join, both trim modes, both vertex kinds, both fill rules, png ImageAsset, every interpolator), plus a second artboard (exercises `Some("B")`). Canonicalize it with `convert`, then `cargo run -p vbie-cli -- convert ../fixtures/kitchen-sink.vbie.json ../fixtures/kitchen-sink.vbie`.
- [ ] **Step 2: Write failing tests**
  - CLI `kitchen_sink_round_trips`: `convert kitchen-sink.vbie.json <tmp>.vbie` == `fixtures/kitchen-sink.vbie`; `convert kitchen-sink.vbie <tmp>.vbie.json` == the JSON text; `validate fixtures/kitchen-sink.vbie` → stdout `ok: <n> objects, format 1.0\n`, empty stderr.
  - CLI `dump_kitchen_sink_matches_golden`: `dump fixtures/kitchen-sink.vbie --time 0.5` stdout == `fixtures/golden/kitchen-sink/t0500.txt`.
  - golden `kitchen_sink_uses_every_opcode`: across its `t0000` and `s####` frames, the decoded commands include every opcode `0x01..=0x0F`.
- [ ] **Step 3:** `cargo test -p vbie-runtime -p vbie-cli` → FAIL (no goldens); generate the kitchen-sink goldens with `VBIE_UPDATE_GOLDEN=1`; rerun without it → PASS.
- [ ] **Step 4: CI.** In the `rust` job, after the golden/codegen steps:
  ```yaml
  - name: Fixtures validate
    run: for f in ../fixtures/*.vbie.json ../fixtures/*.vbie; do cargo run -q -p vbie-cli -- validate "$f" || exit 1; done
  ```
- [ ] **Step 5: Docs.**
  - `docs/adr/0004-draw-list-v1.md` (Status: Accepted): the opcode table and byte layouts, enum bytes, debug-text lines and names, frame structure, and every entry under "Calls" (the trim/dash, Elastic and Spring formulas, the tolerance 0.1 and `MAX_DASHES`); it names the contract golden and the fixture/golden layout (`t####` fresh instance, `s####` one instance in sequence) as P1c's replay contract.
  - `AGENTS.md`: status "P1b: shapes, paint, composition and animation in the core; draw list v1 (ADR-0004)"; the fixtures line lists the golden layout and `VBIE_UPDATE_GOLDEN=1`.
  - `core/AGENTS.md`: `vbie-draw` = "draw list v1 encoder/decoder/debug text"; `vbie-runtime` = "scene graph, geometry and path effects, animation, draw-list emitter".
- [ ] **Step 6: Verify** `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --fail-under-lines 90` → PASS; the CI loop above run locally from `core/` → exit 0; `scripts/build-wasm.sh && pnpm --filter @vbie/web test` → PASS; `git status --porcelain ../fixtures/golden/bounce/t*` → empty.
- [ ] **Step 7: Commit** `docs: add ADR-0004 draw list v1 and the kitchen-sink fixture` (+ Co-Authored-By line).
