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
| 0x10 | MASK_BEGIN | `mode u8` (`0 alpha`, `1 luminance`, `2 alpha-inverted`, `3 luminance-inverted`) — P3c (v1.1) |
| 0x11 | MASK_CONTENT | none — switches mask block from mask shapes to masked content — P3c (v1.1) |
| 0x12 | MASK_END | none — composites masked content through mask onto parent — P3c (v1.1) |

STROKE `paint`: paintKind 0 = solid `argb u32`; 1 = linear `x0 y0 x1 y1 f32 × 4, stopCount u32, stops`; 2 = radial `cx cy radius f32 × 3, stopCount u32, stops`.

Enum bytes: verb Move 0, Line 1, Cubic 2, Close 3; rule nonzero 0, evenodd 1; cap butt 0, round 1, square 2; join miter 0, round 1, bevel 2; blend normal 0, multiply 1, screen 2, overlay 3, darken 4, lighten 5, colorDodge 6, colorBurn 7, hardLight 8, softLight 9, difference 10, exclusion 11; mime png 0, jpeg 1; paintKind solid 0, linear 1, radial 2; mask alpha 0, luminance 1, alpha-inverted 2, luminance-inverted 3. Unknown values are decode errors: `UnknownFillRule` for rules, `UnknownValue { offset, field, value }` for `cap`, `join`, `paint`, `blend`, `mime` and `mask` (Display `unknown {field} {value} at offset {offset}`, offset = that byte).

### Debug text

One line per command, numbers with 3 decimals: `n = round_half_away_from_zero(f64(v) × 1000)`, clamped to `±(2^53 − 1)` (NaN → 0), printed as `n / 1000` `.` `n % 1000` (3 digits); `n == 0` prints `0.000`, never `-0.000`. The clamp keeps every value an exact integer in all three languages (TS numbers are f64); a draw list holds only finite values, so it only shows on hand-made buffers. Rust implements the clamp in P1b; TS and Dart follow in P1c, and the huge-value vectors in the `vbie-draw` debug tests then move to `fixtures/debug-num-vectors.txt`. The text is lossy (3 decimals, clamped); the `.bin` is authoritative, and two draw lists with equal text may differ in bytes.

Lines:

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
MASK_BEGIN <alpha|luminance|alpha-inverted|luminance-inverted>
MASK_CONTENT
MASK_END
```

Names: rule `nonzero|evenodd`; cap `butt|round|square`; join `miter|round|bevel`; mime `png|jpeg`; blend `normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion` (CSS spelling, index = value); mask `alpha|luminance|alpha-inverted|luminance-inverted`. The exact `SAVE`, `RESTORE`, `TRANSFORM`, `FILL_SOLID` and `DEFINE_PATH` spellings are those of the P0 goldens and are not changed.

### Frame structure

```
path section   per path in id order: DEFINE_PATH | UPDATE_PATH | FREE_PATH (Call 14)
image section  first draw / after invalidate: DEFINE_IMAGE per referenced asset, id order
SAVE
TRANSFORM fit
  CLIP_PATH* for artboard-level ClipPath children
  node* (artboard children, file order)
RESTORE

node = skip with its subtree if opacity <= 0, if its local matrix is not finite,
       or if fit·world (composed in f32, as the platform composes it) is not finite
       SAVE, TRANSFORM local, CLIP_PATH* (ClipPath children, file order),
       [LAYER_BEGIN opacity blend], body, [LAYER_END], RESTORE
body: Group -> child nodes in file order; Shape -> its Fill/Stroke paints in file order;
      Image -> IMAGE id (-w/2, -h/2, w, h) opacity
```

Paint alpha folding: `a' = clamp(round_half_away(a × factor), 0, 255)` on each argb (solid and every stop); factor 1 leaves the color untouched.

### Replay contract for P1c (fixtures and goldens)

`fixtures/golden/contract/drawlist.{bin,txt}` is the byte-level contract every decoder (TS, Dart) must reproduce. `fixtures/<name>.vbie.json` for `bounce, groups, shapes, paint, clip, images, effects, animation, kitchen-sink` each have `fixtures/golden/<name>/{t,s}{0000,0250,0500,1000}.{bin,txt}` for their first artboard, and `fixtures/golden/kitchen-sink-B/` holds the same frames for the kitchen-sink artboard `B` (`Instance::new(file, Some("B"), None)`):

- `t####`: a fresh instance advanced by the time, then drawn once (carries path and image definitions).
- `s####`: one instance advanced in sequence through 0, 0.25, 0.5, 1.0 and drawn at each stop, so later frames carry `UPDATE_PATH` / `FREE_PATH` and no definitions.

Goldens are written only by `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`, never by hand. `fixtures/kitchen-sink.vbie` is the binary form of the kitchen-sink JSON (made with `vbie convert`); its two artboards (`Main`, `B`, both with goldens) exercise artboard selection.

`fixtures/golden-img/<dir>/t####.png` holds the reference renderer's (`vbie-raster`) picture of each `t####.bin`, the image the Web and Flutter replays are compared against; `fixtures/README.md` describes them and the conformance rule.

Replay rules (normative; every platform implements them the same way):

- **State stack**: `SAVE` and `LAYER_BEGIN` push onto one stack; `RESTORE` and `LAYER_END` each pop the top entry whatever its kind. Popping a layer restores the transform and clip of its `LAYER_BEGIN`, then composites. Popping an empty stack is a no-op (never the host's state). Entries still open at the end are popped in order.
- **Paths**: `DEFINE_PATH` on a known id replaces its geometry. `UPDATE_PATH` on an unknown id acts as `DEFINE_PATH`. `FREE_PATH` on an unknown id is a no-op. `FILL_*`, `STROKE` or `CLIP_PATH` referencing an unknown or freed id is skipped. A path whose first verb is not `MOVE` starts at (0, 0). `CLIP_PATH` on a known id whose geometry is empty (nothing drawable) clips everything.
- **Images**: decoding is asynchronous; until an image is decoded, `IMAGE` for its id is skipped (it draws on a later frame). A decode failure, or `IMAGE` with an unknown id, is skipped. `DEFINE_IMAGE` on a known id replaces it. `IMAGE` stretches the full image to its rect. Sampling is clamp-to-edge with the filtering rule in [Q2](#q2--sampling-minified-images). `DEFINE_IMAGE` with bytes identical to the held image is a no-op (no re-decode). JPEG EXIF orientation is never applied: the core removes APP1 `Exif` segments (also when preceded by `0xFF` fill bytes) at load from every asset whose bytes are a JPEG, whatever its declared mime, so no platform sees it.
- **Gradients**: spread is pad. Colors interpolate in unpremultiplied sRGB. Radial gradients have inner radius 0 and the focal point at the center. Gradient geometry is in the space of the current transform. Stops are stable-sorted by their clamped position. A linear gradient whose length (start to end, f32) is <= 1/32768 and a radial one with radius <= 1/32768 draw a solid of the last stop. Non-finite geometry (a NaN or infinite point or radius) skips the paint.
- **Layers**: `LAYER_BEGIN` starts a transparent offscreen layer that inherits the current transform and clip. `LAYER_END` composites it with its opacity and blend mode (W3C Compositing and Blending separable formulas, source-over) through the clip that was active at `LAYER_BEGIN`. At most 32 layers are open at once (`MAX_LAYER_DEPTH`): a `LAYER_BEGIN` while 32 are open acts as `SAVE` (its opacity and blend are ignored) and the entry it pushes pops like a `SAVE`, so its `LAYER_END` acts as `RESTORE`. This bounds offscreen memory on hand-made buffers; the core nests far fewer. **Layer collapse**: a `LAYER_BEGIN` (under the depth limit) whose next command is one `FILL_SOLID`, `FILL_LINEAR`, `FILL_RADIAL`, `STROKE` or `IMAGE` and whose command after that is its `LAYER_END` may be replayed without an offscreen: SAVE, that draw with the layer opacity multiplied into its alpha and the layer blend as its blend mode, RESTORE. Any other command in between (SAVE, RESTORE, TRANSFORM, CLIP_PATH, a path or image definition, a nested layer, a second draw) keeps the offscreen layer. One draw composited through one layer equals that draw blended directly; the Web and Flutter replays collapse (one-command lookahead), the reference renderer does not.
- **Clips**: anti-aliased. `CLIP_PATH` intersects with the current clip; `RESTORE` (or `LAYER_END`) restores it.
- **Values the core never emits** (hand-made buffers) are handled identically everywhere: opacities and stop positions are clamped to [0, 1] (NaN becomes 0); `STROKE` with a thickness that is not > 0, `IMAGE` with a width or height that is not > 0, and gradients with fewer than 2 stops or a radial radius that is not > 0 are skipped; a non-finite `miterLimit` becomes 4 and a finite one < 1 becomes 1; a path is built up to the first verb lacking points; an `IMAGE` with a non-finite rect is skipped; a `CLIP_PATH` with a non-finite matrix is skipped. A non-finite `TRANSFORM` is undefined.
- **Transforms**: the platform never receives a matrix whose composition with the current transform is not finite. The core skips the subtree instead (frame structure above, Call 12).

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
12. **Clip** emits `CLIP_PATH` after the clipped node's `TRANSFORM`. It carries the source path's matrix relative to the current CTM, `W⁻¹·S` in artboard space. `W` and `S` are world matrices composed in f32 (parent × local); only `W⁻¹·S` is computed in f64 and cast once. If `W` is singular, the source path is empty, or the matrix or its product with the current CTM (f32) is not finite, the node's subtree is skipped. A source Shape in another artboard makes the ClipPath ignored. The source draws normally, so a Shape without paint is a pure clip.
13. **Gradients are normalized in the core**: stops are sorted by position (stable) and clamped to [0, 1]. 0 stops: the paint is skipped. 1 stop: solid in that color. Degenerate geometry (linear `start == end`, radial `radius <= 0`): solid in the last stop's color. A platform therefore always gets >= 2 stops.
14. **Path lifecycle**: a path is DEFINEd when it first becomes non-empty and UPDATEd when its geometry changes. It is FREEd when its geometry becomes empty (zero verbs), and paint ops on an empty path are skipped. A generated path with a non-finite point (finite inputs can overflow, e.g. a vertex plus its handle at 3e38) is empty. Replay contract: `UPDATE_PATH` on an unknown id behaves like `DEFINE_PATH`; `FREE_PATH` on an unknown id is a no-op.
15. **Path effects** apply to Strokes only (the first `TrimPath` and the first `Dash` child; extra ones are ignored), trim first, then dash. Flattening tolerance is 0.1 local units (`FLATTEN_TOLERANCE`). At most 10 000 dashes per path (`MAX_DASHES`); beyond that the path is drawn undashed. The dash estimate is `(ceil(len / sum) + 1) × pairs`, so the cap holds exactly. At most 2 000 000 generated points per artboard per pose (`MAX_POINTS_PER_ARTBOARD`), base and effect paths counted in id order; a path that would take the total past it is generated empty (FREEd, its paints skipped). The budget is enforced while generating: a Shape's geometry stops before the append that would pass the remaining budget, so an over-budget path is never built in memory. An effect whose base was emptied is empty. Zero-length dash segments are dropped, so a dotted line (`0` on, gap off, round cap) draws nothing; that is a known limitation.
16. **Spring is normalized**: the segment's normalized time `t ∈ [0,1]` is the spring time in seconds, whatever the keyframe spacing. Spring: `w0 = sqrt(k/m)`, `z = c / (2 sqrt(k m))`; under-damped `x = 1 - e^(-z w0 t) (cos(wd t) + z w0 / wd · sin(wd t))` with `wd = w0 sqrt(1 - z²)`; critically damped `x = 1 - e^(-w0 t)(1 + w0 t)`; over-damped from the two real roots. **Elastic** uses Penner's formulas: `out(t) = a · 2^(-10 t) · sin((t - s) · 2π / p) + 1` with `a = max(amplitude, 1)`, `s = p / 2π · asin(1/a)`; ease-in is `1 - out(1 - t)`, ease-in-out joins the halves at 0.5. Both return 0 for `t <= 0` and 1 for `t >= 1`. Spring fallbacks: mass or stiffness <= 0 or non-finite gives linear easing; a negative or non-finite damping counts as 0.
17. **Speed** multiplies `dt`. A non-positive speed means no playback; there is no reverse play in P1b.
18. **Images**: image id = 1-based index of the `ImageAsset` in file order (file-global). `DEFINE_IMAGE` is sent on the first draw and after `invalidate_paths`, only for assets that an Image in the drawn artboard references. An Image draws centered: rect `(-w/2, -h/2, w, h)`.
19. **Not animatable**: `uint`, `enum`, `bool` and `string` properties (e.g. `points`). A KeyedProperty on them is ignored, and so is one whose keyframe kind does not match the property kind.
20. **Vertex control points** `inX/inY/outX/outY` are offsets relative to the vertex, so moving a vertex moves its handles.

### Controller rulings and known limitations

- **Determinism**: transcendental math in geometry and interpolators (`sin`, `cos`, `exp`, `powf`, `asin`, `sqrt` of non-squares) runs in f64 and is cast to f32 once, so macOS-generated goldens match Linux CI. Correctly rounded ops like `sqrt` may stay f32; lengths are `sqrt(dx² + dy²)` in f64 cast once, never libm `hypot`. Every value written to a draw list is finite. The reference renderer is the exception it cannot remove: tiny-skia's stroker calls libm `acos`, `cos` and `powf`, so Linux CI may differ from macOS by a pixel on round joins and caps; the exact image-golden check in CI is the test of it.
- **Dash at a closed contour's start is unjoined**: a dash crossing the start point of a closed contour is emitted as two subpaths, so round and square caps show a seam. This differs from Skia's `SkDashPath`. The image goldens do not test it: the reference renderer draws the dash geometry the core emits, so it agrees by construction; a comparison against Skia's own dashing is a later item.
- **Sequential multi-contour trim**: the wrapped part starts with a new `M`; only a single closed contour continues the subpath. Several contours with a wrap show a seam cap.
- **`MAX_DEPTH` 256**: nodes nested deeper are dropped (stack safety on hostile files).
- **`MAX_POINTS` 1024**: Polygon and Star clamp the vertex count; larger counts render as 1024.
- **Opacity** is clamped to [0, 1] in the emitter.
- **Gradient interpolation** relies on the platforms' native unpremultiplied interpolation (HTML canvas spec, Skia, tiny-skia). Flutter's Impeller backend is not exercised by `flutter test`; check it on device.
- **Non-finite fallbacks** (in the core; replay rules above cover hand-made buffers): non-finite gradient geometry gives a solid of the last stop; a NaN stop position becomes 0; a non-finite stroke thickness skips the stroke; a non-finite `miterLimit` becomes 4 and one below 1 becomes 1 (Canvas2D ignores values <= 0); a path with a non-finite point is empty; a node whose local or composed matrix is not finite is skipped with its subtree.
- **Image size cap (core-enforced)**: at load the core reads each image asset's header (PNG `IHDR`, JPEG first `SOF` before `SOS`) whatever its declared mime. An asset whose header is unreadable (neither of those) or whose width or height is over 4096 px (`MAX_IMAGE_SIDE`) is emitted as empty bytes, a decode failure on every platform, so no platform decodes a decompression bomb at full size; `vbie validate` warns with the count. `vbie-raster` applies the same 4096 cap to hand-made buffers (checked from the header before allocating). Fixtures stay below it.
- **Reference renderer differences** (`vbie-raster` vs the platforms; fixtures avoid them or stay inside the conformance tolerance): JPEGs in CMYK32 or L16 pixel formats are decode failures in `vbie-raster` (browsers and Flutter decode them); tiny-skia's `draw_pixmap` draws image edges aliased and samples nearest when the placement is a pure translate; layer content under an inherited anti-aliased clip counts the clip's edge coverage twice in the reference (the content is clipped, then composited through the same clip: c²) while Canvas2D applies it once (c); anti-aliased edge coverage is quantized differently by tiny-skia and Skia, so edge pixels differ (conformance overrides in `fixtures/golden-img/overrides.json`); on upscaled images Skia's bilinear is quantized (about 1/16 weight steps) while tiny-skia's is smooth, so interior pixels differ by up to about 26/255 with identical alpha.
- **Inexpressible artboard-level clip** (singular, empty or non-finite): the frame holds only definitions (`DEFINE_*` / `UPDATE_*` / `FREE_*`), no scene and no fit `SAVE` / `RESTORE`; nothing would be visible anyway.
- **Cost of these calls**: they were accepted as rulings without a separate design round and are listed here for later revision; changing one after the first release is a format evolution under ADR-0003.

## Consequences

- P1c implements one replay per platform against the contract golden and the fixture goldens above.
- The draw list is versioned with the format; new opcodes need a new entry here.

## Q2 — sampling minified images

Images keep bilinear sampling at native size and above. At scale `s` of
one half or smaller, the backends select level `floor(log2(1 / s))` from a
premultiplied area-filtered mip chain, clamped to its available levels.
The scale is the smaller projected length of the source pixel axes. For a
textured triangle it includes the triangle's UV-to-position transform.
Flutter includes the view's device pixel ratio when projecting onto a
`CustomPaint` canvas. The draw list and file format are unchanged.

The explicit mip path samples one level per draw or triangle. The V4 spec
originally called for continuous trilinear blending. Canvas2D's high
smoothing preference alone lost the stripe pattern at 25% and took 133.6 ms
in the scrub below. Flutter's medium-quality sampler returned 95/255 instead
of 64/255 at a quarter-pixel translation. Explicit area levels give both
backends the same stripe average and keep one texture draw per image. Images
can change sharpness at level boundaries. Canvas2D uses high smoothing at
minification. Flutter uses medium while a requested level is unavailable
and bilinear sampling on cached levels. It requests a repaint after levels
are ready and disposes them when the asset is replaced.
[HTML Canvas interpolation](https://html.spec.whatwg.org/multipage/canvas.html)
[Flutter FilterQuality](https://api.flutter.dev/flutter/dart-ui/FilterQuality.html)

The quarter-scale fixture covers a textured mesh and an independently
translated image. Its quarter-scale image interior is 64/255 gray, up from
0 with the previous reference filter. The four fixture frames pass the
default image tolerance on Web and Flutter. Existing goldens are unchanged.

In a warmed 60-frame desktop Chrome scrub of a 1,024 px source varying
between 244 and 268 px, the median readback-inclusive draw time was 84.9 ms
with the previous bilinear sampler and 67.3 ms with cached levels. A cold
4,096 px square built its two cached levels in 0.5 ms before readback,
compared with 255.2 ms in the explicit readback-and-average prototype.
The Web backend uses a native bilinear blit at exact half steps and
area-weighted readback when a source dimension is odd.
