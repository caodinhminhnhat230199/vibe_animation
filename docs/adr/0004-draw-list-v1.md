# ADR-0004: Draw list v1 and the P1 features

Status: Accepted

## Context

P1b adds shapes, paint, clipping, images, composition and richer animation to the core. The core stays the only place that computes geometry, so the draw list grows from five opcodes to fifteen while the platforms stay replay-only. This ADR freezes draw list v1, records the calls the P1b plan made, and lists the rulings and limits that came up while building it.

## Decision

### Draw list v1

Little-endian, no padding, one buffer per frame. `0x01-0x05` are unchanged from P0.

| op | name | payload after the opcode byte |
|---|---|---|
| 0x01 | DEFINE_PATH | `id u32 \| verbCount u32 \| verb u8 × verbCount \| pointCount u32 \| (x f32, y f32) × pointCount` |
| 0x02 | SAVE | none |
| 0x03 | RESTORE | none |
| 0x04 | TRANSFORM | `a b c d tx ty` f32 × 6 (concatenated) |
| 0x05 | FILL_SOLID | `pathId u32 \| argb u32 \| rule u8` |
| 0x06 | UPDATE_PATH | same as DEFINE_PATH (replaces the geometry of `id`) |
| 0x07 | FREE_PATH | `id u32` |
| 0x08 | CLIP_PATH | `pathId u32 \| rule u8 \| a b c d tx ty f32 × 6` (path matrix relative to the current CTM; intersects the clip until the enclosing RESTORE / LAYER_END) |
| 0x09 | FILL_LINEAR | `pathId u32 \| rule u8 \| x0 y0 x1 y1 f32 × 4 \| stopCount u32 \| (position f32, argb u32) × stopCount` |
| 0x0A | FILL_RADIAL | `pathId u32 \| rule u8 \| cx cy radius f32 × 3 \| stopCount u32 \| stops` |
| 0x0B | STROKE | `pathId u32 \| thickness f32 \| cap u8 \| join u8 \| miterLimit f32 \| paintKind u8 \| paint` |
| 0x0C | LAYER_BEGIN | `opacity f32 \| blend u8` (opens an isolated group; brackets like SAVE) |
| 0x0D | LAYER_END | none (composites with the opacity and blend of the matching LAYER_BEGIN; restores like RESTORE) |
| 0x0E | DEFINE_IMAGE | `id u32 \| mime u8 \| byteLength u32 \| bytes` |
| 0x0F | IMAGE | `id u32 \| x y width height f32 × 4 \| opacity f32` (rect in the current CTM) |

STROKE `paint`: paintKind 0 = solid `argb u32`; 1 = linear `x0 y0 x1 y1 f32 × 4, stopCount u32, stops`; 2 = radial `cx cy radius f32 × 3, stopCount u32, stops`.

Enum bytes: verb Move 0, Line 1, Cubic 2, Close 3; rule nonzero 0, evenodd 1; cap butt 0, round 1, square 2; join miter 0, round 1, bevel 2; blend normal 0, multiply 1, screen 2, overlay 3, darken 4, lighten 5, colorDodge 6, colorBurn 7, hardLight 8, softLight 9, difference 10, exclusion 11; mime png 0, jpeg 1; paintKind solid 0, linear 1, radial 2. Unknown values are decode errors: `UnknownFillRule` for rules, `UnknownValue { offset, field, value }` for `cap`, `join`, `paint`, `blend` and `mime` (Display `unknown {field} {value} at offset {offset}`, offset = that byte).

### Debug text

One line per command, numbers with 3 decimals (round half away from zero, never `-0.000`):

```
DEFINE_PATH <id> <verbs and points>
UPDATE_PATH <id> <verbs and points exactly as DEFINE_PATH>
FREE_PATH <id>
SAVE
RESTORE
TRANSFORM <a> <b> <c> <d> <tx> <ty>
FILL_SOLID <id> 0x<argb8> <rule>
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

Names: rule `nonzero|evenodd`; cap `butt|round|square`; join `miter|round|bevel`; mime `png|jpeg`; blend `normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion` (CSS spelling, index = value). The exact `SAVE`, `RESTORE`, `TRANSFORM`, `FILL_SOLID` and `DEFINE_PATH` spellings are those of the P0 goldens and are not changed.

### Frame structure

```
path section   per path in id order: DEFINE_PATH | UPDATE_PATH | FREE_PATH (Call 14)
image section  first draw / after invalidate: DEFINE_IMAGE per referenced asset, id order
SAVE
TRANSFORM fit
  CLIP_PATH* for artboard-level ClipPath children
  node* (artboard children, file order)
RESTORE

node = skip if opacity <= 0
       SAVE, TRANSFORM local, CLIP_PATH* (ClipPath children, file order),
       [LAYER_BEGIN opacity blend], body, [LAYER_END], RESTORE
body: Group -> child nodes in file order; Shape -> its Fill/Stroke paints in file order;
      Image -> IMAGE id (-w/2, -h/2, w, h) opacity
```

Paint alpha folding: `a' = clamp(round_half_away(a × factor), 0, 255)` on each argb (solid and every stop); factor 1 leaves the color untouched.

### Replay contract for P1c (fixtures and goldens)

`fixtures/golden/contract/drawlist.{bin,txt}` is the byte-level contract every decoder (TS, Dart) must reproduce. `fixtures/<name>.vbie.json` for `bounce, groups, shapes, paint, clip, images, effects, animation, kitchen-sink` each have `fixtures/golden/<name>/{t,s}{0000,0250,0500,1000}.{bin,txt}`:

- `t####`: a fresh instance advanced by the time, then drawn once (carries path and image definitions).
- `s####`: one instance advanced in sequence through 0, 0.25, 0.5, 1.0 and drawn at each stop, so later frames carry `UPDATE_PATH` / `FREE_PATH` and no definitions.

Goldens are written only by `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`, never by hand. `fixtures/kitchen-sink.vbie` is the binary form of the kitchen-sink JSON (made with `vbie convert`); its two artboards exercise artboard selection.

### Calls (decisions the P1b plan made)

1. **`since` stays `"1.0"`** (omitted) on every P1b entry and `format.minor` stays 0: format 1.0 has not been released, so P1b completes 1.0 rather than evolving it. The ADR-0003 "Evolving v1" rules apply from the first release on.
2. **One node type `Group`** (key 2). The registry has no inheritance, so a separate `Node` type would add nothing.
3. **Dash list = `DashSegment` children** of `Dash`, one `length` each, in file order. They alternate on/off like SVG `stroke-dasharray`; an odd count is repeated twice.
4. **Color keyframes = separate type `KeyframeColor`** with `colorValue: color`. A property has one kind, and `value` is float.
5. **Interpolators are types**: `HoldInterpolator`, `ElasticInterpolator`, `SpringInterpolator` beside `CubicInterpolator`. An absent `interp` means linear.
6. **Enum spellings avoid Dart reserved words**: `Easing { easeIn, easeOut, easeInOut }`. Property names are unique registry-wide, so the TrimPath mode is `mode` and the vertex kind is `vertexKind`.
7. **One path per Shape**: the geometry children of a Shape are concatenated, in file order, into one path.
8. **Path ids** are assigned in depth-first pre-order of the artboard tree (children in file order). A Shape gets the next id. A Stroke with a `TrimPath` or `Dash` child also gets the next id, for its effect path. Path id = index + 1.
9. **Blend mode** lives on Shape only and is expressed with `LAYER_BEGIN(opacity, blend)`. Paint opcodes carry no blend byte.
10. **Opacity rule**: a node opens a layer when `blendMode != normal`, or when its opacity is < 1 and it has more than one drawable (one Fill or Stroke on a Shape that has geometry, or one Image). When a node opens a layer, the layer opacity is the inherited factor × the node opacity and the factor inside resets to 1. Otherwise the node opacity multiplies the inherited factor, which is folded into paint alpha or IMAGE opacity. A node whose opacity is <= 0 is skipped with its subtree.
11. **Origin** `originX/originY` are in local units: `local = T(x,y)·R(rotation)·S(scaleX,scaleY)·T(-originX,-originY)`. When both are 0 the matrix is exactly `Mat2D::from_trs`.
12. **Clip** emits `CLIP_PATH` after the clipped node's `TRANSFORM`. It carries the source path's matrix relative to the current CTM, `W⁻¹·S` in artboard space, computed in f64. If `W` is singular, the source path is empty, or the matrix is not finite, the node's subtree is skipped. A source Shape in another artboard makes the ClipPath ignored. The source draws normally, so a Shape without paint is a pure clip.
13. **Gradients are normalized in the core**: stops are sorted by position (stable) and clamped to [0, 1]. 0 stops: the paint is skipped. 1 stop: solid in that color. Degenerate geometry (linear `start == end`, radial `radius <= 0`): solid in the last stop's color. A platform therefore always gets >= 2 stops.
14. **Path lifecycle**: a path is DEFINEd when it first becomes non-empty and UPDATEd when its geometry changes. It is FREEd when its geometry becomes empty (zero verbs), and paint ops on an empty path are skipped. Replay contract: `UPDATE_PATH` on an unknown id behaves like `DEFINE_PATH`; `FREE_PATH` on an unknown id is a no-op.
15. **Path effects** apply to Strokes only (the first `TrimPath` and the first `Dash` child; extra ones are ignored), trim first, then dash. Flattening tolerance is 0.1 local units (`FLATTEN_TOLERANCE`). At most 10 000 dashes per path (`MAX_DASHES`); beyond that the path is drawn undashed. The dash estimate is `(ceil(len / sum) + 1) × pairs`, so the cap holds exactly.
16. **Spring is normalized**: the segment's normalized time `t ∈ [0,1]` is the spring time in seconds, whatever the keyframe spacing. Spring: `w0 = sqrt(k/m)`, `z = c / (2 sqrt(k m))`; under-damped `x = 1 - e^(-z w0 t) (cos(wd t) + z w0 / wd · sin(wd t))` with `wd = w0 sqrt(1 - z²)`; critically damped `x = 1 - e^(-w0 t)(1 + w0 t)`; over-damped from the two real roots. **Elastic** uses Penner's formulas: `out(t) = a · 2^(-10 t) · sin((t - s) · 2π / p) + 1` with `a = max(amplitude, 1)`, `s = p / 2π · asin(1/a)`; ease-in is `1 - out(1 - t)`, ease-in-out joins the halves at 0.5. Both return 0 for `t <= 0` and 1 for `t >= 1`.
17. **Speed** multiplies `dt`. A non-positive speed means no playback; there is no reverse play in P1b.
18. **Images**: image id = 1-based index of the `ImageAsset` in file order (file-global). `DEFINE_IMAGE` is sent on the first draw and after `invalidate_paths`, only for assets that an Image in the drawn artboard references. An Image draws centered: rect `(-w/2, -h/2, w, h)`.
19. **Not animatable**: `uint`, `enum`, `bool` and `string` properties (e.g. `points`). A KeyedProperty on them is ignored, and so is one whose keyframe kind does not match the property kind.
20. **Vertex control points** `inX/inY/outX/outY` are offsets relative to the vertex, so moving a vertex moves its handles.

### Controller rulings and known limitations

- **Determinism**: transcendental math in geometry and interpolators (`sin`, `cos`, `exp`, `powf`, `asin`, `sqrt` of non-squares) runs in f64 and is cast to f32 once, so macOS-generated goldens match Linux CI. Correctly rounded ops like `sqrt` may stay f32. Every value written to a draw list is finite.
- **Dash at a closed contour's start is unjoined**: a dash crossing the start point of a closed contour is emitted as two subpaths, so round and square caps show a seam. This differs from Skia's `SkDashPath`; revisit in P1c if image goldens against a reference disagree.
- **Sequential multi-contour trim**: the wrapped part starts with a new `M`; only a single closed contour continues the subpath. Several contours with a wrap show a seam cap.
- **`MAX_DEPTH` 256**: nodes nested deeper are dropped (stack safety on hostile files).
- **`MAX_POINTS` 1024**: Polygon and Star clamp the vertex count; larger counts render as 1024.
- **Opacity** is clamped to [0, 1] in the emitter.
- **Non-finite fallbacks**: non-finite gradient geometry gives a solid of the last stop; a NaN stop position becomes 0; a non-finite stroke thickness skips the stroke; a non-finite `miterLimit` becomes 4.
- **Inexpressible artboard-level clip** (singular, empty or non-finite): the frame holds only definitions (`DEFINE_*` / `UPDATE_*` / `FREE_*`), no scene and no fit `SAVE` / `RESTORE`; nothing would be visible anyway.
- **Cost of these calls**: they were accepted as rulings without a separate design round and are listed here for later revision; changing one after the first release is a format evolution under ADR-0003.

## Consequences

- P1c implements one replay per platform against the contract golden and the fixture goldens above.
- The draw list is versioned with the format; new opcodes need a new entry here.
