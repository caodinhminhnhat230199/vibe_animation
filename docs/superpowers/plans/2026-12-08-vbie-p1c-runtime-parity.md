# vbie P1c — Runtime parity, image conformance, P0 debt Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `@vbie/web` (Canvas2D) and `vbie_flutter` (dart:ui) decode and replay every draw list v1 opcode exactly as ADR-0004 says, proven by shared draw-list goldens and by image goldens from a tiny-skia reference renderer; the P0 debt from ADR-0002 is paid.

**Architecture:** First the core closes two P1b carry-overs (geometry budget enforced while generating; EXIF stripped from JPEG assets) and ADR-0004 pins the last open replay rules. Then each language gets a v1 decoder whose debug text equals Rust's on the contract golden and every fixture golden. A new crate `vbie-raster` replays draw lists with tiny-skia and writes `fixtures/golden-img/**.png`; TS (Vitest + `@napi-rs/canvas`) and Dart (`flutter test`, `PictureRecorder`) render the same `.bin` goldens and compare pixels under one shared tolerance rule. Last come the web ticker and zero-copy WASM view, SPM for the Flutter plugin, and galleries that list every fixture.

**Tech Stack:** Rust (edition 2024, tiny-skia `=0.12.0`, jpeg-decoder `=0.3.2`), TypeScript (Vitest 3, `@napi-rs/canvas` `1.2.0`), Dart/Flutter 3.47.2 (`dart:ui`), wasm-bindgen, Swift Package Manager, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-08-vbie-p1-design.md` (section "P1c — Runtime parity, image conformance, P0 debt"; constraints). Draw list and replay rules: `docs/adr/0004-draw-list-v1.md`. P0 debt list: `docs/adr/0002-p0-spike-results.md`. Carry-overs: `.superpowers/sdd/2026-12-08-vbie-p1b-shapes-animation/progress.md` (last lines). Style reference: `docs/superpowers/plans/2026-12-08-vbie-p1b-shapes-animation.md`.

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml` (repo root); Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM.
- Workspace lints: `unsafe` only in `vbie-ffi`; `vbie-wasm` keeps `forbid(unsafe_code)` (ADR-0005, Task 11). No `unwrap`/`expect` outside tests.
- Core line coverage ≥ 90 % (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`, and from Task 5 `vbie-raster`).
- Layer rules: `vbie-raster` depends on `vbie-draw` only; `vbie-cli` may depend on it. Adapters thin; platforms never compute geometry.
- ≤ ~400 changed lines per task excluding generated files, fixtures and goldens; split files beyond ~400 lines.
- Every new dependency is pinned to an exact version (`=x.y.z` in Cargo, `"x.y.z"` in package.json).
- Goldens (`fixtures/golden/**`, `fixtures/golden-img/**`) are written only by tests with `VBIE_UPDATE_GOLDEN=1`, inspected, committed; never by hand. `fixtures/golden/bounce/**` stays byte-identical.
- Conventional commits, local only — branch `feat/p1-format-v1`, never push. Commit with `git commit -m "<subject>" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"` (message ends with a blank line and that trailer).
- Local shell (this Mac): run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`. Flutter commands use `fvm flutter` / `fvm dart`.

## Calls (decisions this plan makes; Task 2 and Task 11 record them in ADRs)

1. **Budget during generation**: `generate` receives the remaining point budget; Shape geometry checks before every append and stops (no further allocation) once it would exceed it; an effect path (bounded by its base and `MAX_DASHES`) is checked once it is built.
2. **Contour length** uses one helper `geom::length(dx, dy)` (f64 sum and sqrt, cast once) in `shapes.rs` and `measure.rs`. A contour whose f32 length overflowed used to be dropped; it is now measured.
3. **State stack**: SAVE and LAYER_BEGIN push onto one stack; RESTORE and LAYER_END each pop the top entry whatever its kind. Popping a layer restores the transform and clip of its LAYER_BEGIN, then composites. Popping an empty stack is a no-op (never the host's state). Entries still open at the end are popped in order.
4. **Unpremultiplied gradients** come from the platforms' native interpolation: the HTML canvas spec mandates "without premultiplying", Skia (Chrome, `@napi-rs/canvas`, Flutter-Skia) and tiny-skia interpolate unpremultiplied. No stop expansion. The paint fixture gains a transparent-to-opaque gradient so a premultiplying backend fails conformance. Flutter Impeller is not exercised by `flutter test`; ADR-0004 lists it as a device-only check.
5. **EXIF orientation is removed in the core**: browsers and Flutter apply EXIF orientation, tiny-skia's path does not, so `vbie-runtime` strips APP1 `Exif` segments from JPEG assets at load. Platforms never see EXIF.
6. **`DEFINE_IMAGE` with identical bytes is a no-op** (no re-decode): no flicker after `invalidate_paths`, and conformance can prime, await decoding, and replay the same draw list.
7. **Values the core never emits** (hand-made buffers) are handled identically: opacities and stop positions clamped to [0, 1] (NaN → 0); STROKE with thickness not > 0, IMAGE with width or height not > 0, gradients with < 2 stops or radial radius not > 0 are skipped; miterLimit < 1 → 1 (NaN → 4); a path is built up to the first verb lacking points. Non-finite matrices are undefined.
8. **Decode errors** carry exactly the Rust `DecodeError` Display text (`unknown opcode 0x7f at offset 0`, `buffer truncated at offset 1`, …). `fixtures/decode-errors.txt` holds shared vectors; Rust is the oracle. Replay applies the commands before the first malformed one (the core never sends malformed lists; debug text throws without output).
9. **TS keeps `decode() → Command[]`** (it copies out of the input, which the zero-copy WASM view needs); **Dart switches to one walker** over the bytes calling a sink, used by both replay and debug text — no `Command` objects, `decoder.dart` is deleted, `NativeInstance.drawList` returns a view instead of a copy.
10. **Zero-copy WASM needs no `unsafe`**: the instance returns the buffer's address and length (`as_ptr() as usize` is safe Rust) and JS builds `new Uint8Array(memory.buffer, ptr, len)`. ADR-0005 records this and the view's lifetime rule; `vbie-wasm` keeps `forbid(unsafe_code)`.
11. **Reference renderer dependencies**: tiny-skia `=0.12.0` with `default-features = false, features = ["std", "png-format"]` (scalar pipeline → bit-identical pixels on macOS arm64 and Linux x86_64; PNG decode/encode via its `png` 0.18 dependency); jpeg-decoder `=0.3.2`, `default-features = false` (pure safe Rust, stable API, no rayon; zune-jpeg's speed is irrelevant for a reference tool). Rust image-golden check is exact pixel equality.
12. **Image goldens**: one PNG per `t####` frame of every draw-list golden dir except `contract` (10 dirs × 4 = 40 PNGs), rendered at the artboard size the `.bin` was drawn for (≤ 400 × 400). `s####` frames render the same picture and are skipped.
13. **Conformance rule** (TS and Dart identical): straight RGBA8 readback of both images → premultiply `p = (c × a + 127) div 255` → a pixel is *beyond* when any channel differs by more than `maxChannelDiff` (8) → pass when `beyond × 1000 ≤ maxBeyondPermille (5) × width × height`. Overrides live in `fixtures/golden-img/overrides.json` (`{"<dir>": {"maxChannelDiff": n, "maxBeyondPermille": n, "reason": "…"}}`); each key must also be listed with its reason in `fixtures/README.md` (a TS test enforces it).
14. **`@napi-rs/canvas` `1.2.0`** (2026-11-21; `1.2.1` is younger than two weeks).
15. **`vbie render-png <file> --time <s> --size WxH --out <png>`**: exactly this argument order, `--size` required, integers `1..=8192` per side.
16. **SPM**: `runtimes/flutter/ios/vbie_flutter/Package.swift` with a `binaryTarget` for the xcframework (moved to `ios/vbie_flutter/Frameworks/`) and a C target whose source keeps every `vbie_*` symbol alive with a `used` table (no `-force_load`, which SPM would only accept as `unsafeFlags`). The podspec keeps `-force_load` and points at the moved paths.
17. **Galleries**: web lists fixtures with Vite `import.meta.glob` (no copy script); Flutter bundles a symlink `assets/fixtures → ../../../fixtures` and lists it from `AssetManifest`.
18. **Dart enum clash**: render code maps wire bytes to `dart:ui` enums through const lists and does not import the generated schema; any file that needs both imports `../generated/schema.dart` `as schema`.

## Contracts (shared by every task)

### Debug numbers (`n` printed as `n / 1000` `.` `n % 1000` three digits; `n == 0` → `0.000`)

| language | algorithm |
|---|---|
| Rust (unchanged) | `(f64::from(v) * 1000.0).round().clamp(-MAX, MAX) as i64`, `MAX = 9_007_199_254_740_991.0`; integer part `a / 1000` on `u64` |
| TS | `x = v * 1000; r = Math.sign(x) * Math.round(Math.abs(x)); n = Number.isNaN(r) ? 0 : Math.min(Math.max(r, -MAX), MAX)` with `MAX = 2 ** 53 - 1`; integer part `(a - (a % 1000)) / 1000` |
| Dart | `r = (v * 1000).roundToDouble()` (never `round()`, which throws on NaN/∞); `n = r.isNaN ? 0 : r.clamp(-MAX, MAX).toInt()` with `MAX = 9007199254740991.0`; integer part `a ~/ 1000` |

A DEFINE/UPDATE_PATH whose points run out prints each verb letter and only the coordinates that exist (Rust `take(n)` behavior): verbs `M C`, points `(1,2) (3,4)` → `DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000`.

### Replay per opcode and platform (ADR-0004 replay rules + Calls 3, 6, 7)

| op | Canvas2D (TS) | dart:ui (Dart) | tiny-skia (`vbie-raster`) |
|---|---|---|---|
| DEFINE / UPDATE_PATH | `Path2D` up to the first short verb; map set | `Path`, same rule; map set | `PathBuilder`, same rule; `finish() == None` → id treated as unknown |
| FREE_PATH | map delete | map remove | map remove |
| SAVE | `ctx.save()`; push save | `canvas.save()`; `depth++` | push `{ctm, clip}` |
| RESTORE, LAYER_END | pop top (save: `entry.ctx.restore()`; layer: see below); empty → no-op | `depth > 0` → `canvas.restore()`, `depth--`; else no-op | pop top; empty → no-op |
| TRANSFORM | `ctx.transform(a, b, c, d, tx, ty)` | `canvas.transform` with one reused `Float64List(16)` `[a,b,0,0, c,d,0,0, 0,0,1,0, tx,ty,0,1]` | `ctm = ctm.pre_concat(Transform::from_row(a, b, c, d, tx, ty))` |
| CLIP_PATH | `t = getTransform(); transform(m); clip(path, rule); setTransform(t.a…t.f)` | `canvas.clipPath(path.transform(m16)..fillType = rule, doAntiAlias: true)` | clip mask (clone or new `Mask`) `fill_path`/`intersect_path` with `ctm·m`, anti-aliased |
| FILL_* | `fillStyle` = color or gradient; `fill(path, rule)` | reused `Paint` (fill, `color` or `shader`); `path.fillType`; `drawPath` | `fill_path(path, paint{shader, anti_alias: true}, rule, ctm, clip)` |
| STROKE | `strokeStyle`, `lineWidth`, `lineCap`, `lineJoin`, `miterLimit`; `stroke(path)` | reused `Paint` (stroke, width, cap, join, `strokeMiterLimit`); `drawPath` | `stroke_path(path, paint, Stroke{width, line_cap, line_join, miter_limit}, ctm, clip)` |
| LAYER_BEGIN | pooled layer ctx (per depth, target pixel size, recreated on size change): `setTransform(1,0,0,1,0,0); clearRect; save(); setTransform(current)`; push layer; target = layer | `canvas.saveLayer(null, Paint()..color = Color.fromRGBO(0,0,0,opacity)..blendMode = mode)`; `depth++` | new transparent `Pixmap` (target size); push `{ctm, clip, opacity, blend}` |
| layer pop | `layer.restore()`; parent `save(); setTransform(1,0,0,1,0,0); globalAlpha = opacity; globalCompositeOperation = blend; drawImage(layer.canvas, 0, 0); restore()` | `canvas.restore()` | `draw_pixmap(0, 0, layer, PixmapPaint{opacity, blend_mode, quality: Nearest}, identity, clip at begin)` |
| DEFINE_IMAGE | `ImageCache.define`: copy bytes; identical → no-op; `host.decodeImage` async | `VbieImageCache.define`: copy; identical → no-op; `instantiateImageCodec` async | sync decode (PNG `Pixmap::decode_png`; JPEG jpeg-decoder RGB24/L8 → RGBA, other formats = failure); identical → no-op |
| IMAGE | decoded only: `save(); globalAlpha = opacity; imageSmoothingEnabled = true; imageSmoothingQuality = 'low'; drawImage(img, x, y, w, h); restore()` | decoded only: `drawImageRect(img, full src, dst, paint..filterQuality = FilterQuality.low..color = Color.fromRGBO(0,0,0,opacity))` | `draw_pixmap(0, 0, img, PixmapPaint{opacity, SourceOver, Bilinear}, ctm·from_row(w/iw, 0, 0, h/ih, x, y), clip)` |

Colors: TS `rgba(r,g,b,${a / 255})`; Dart `Color(argb)`; tiny-skia `Color::from_rgba8`. Gradients: linear `(x0,y0)→(x1,y1)`; radial center `(cx,cy)`, inner radius 0, focal = center; spread pad (`TileMode.clamp`, `SpreadMode::Pad`); geometry in the current transform (Canvas2D uses the CTM at fill time; tiny-skia's fill transform applies to the shader). Wire index → blend: TS `['source-over','multiply','screen','overlay','darken','lighten','color-dodge','color-burn','hard-light','soft-light','difference','exclusion']`; Dart `BlendMode.srcOver, multiply, screen, overlay, darken, lighten, colorDodge, colorBurn, hardLight, softLight, difference, exclusion`; tiny-skia `SourceOver, Multiply, …, Exclusion`. Cap `butt round square`, join `miter round bevel` in that index order everywhere.

### Conformance render protocol (TS and Dart)

Canvas = golden PNG size, device pixel ratio 1, transparent. Replay the `t####.bin` once (defines paths, starts image decodes), await `imagesReady`, clear, replay the same bytes again, read back straight RGBA8, compare with Call 13.

### Shared decode error vectors — `fixtures/decode-errors.txt` (hex input, space, Rust Display)

```
# draw-list bytes (hex) -> DecodeError Display. Rust is the oracle; TS and Dart must match.
7f unknown opcode 0x7f at offset 0
00 unknown opcode 0x00 at offset 0
0210 unknown opcode 0x10 at offset 1
06 buffer truncated at offset 1
05010000 buffer truncated at offset 1
0101000000010000000900000000 unknown path verb 9 at offset 9
0101000000ffffffff buffer truncated at offset 9
010100000000000000ffffffff buffer truncated at offset 13
0501000000ff00000002 unknown fill rule 2 at offset 9
080000000002 unknown fill rule 2 at offset 5
090000000002 unknown fill rule 2 at offset 5
0a0000000002 unknown fill rule 2 at offset 5
0b010000000000004003000000804000000000ff unknown cap 3 at offset 9
0b010000000000004000030000804000000000ff unknown join 3 at offset 10
0b010000000000004000000000804003 unknown paint 3 at offset 15
09010000000000000000000000000000000000000000ffffffff buffer truncated at offset 26
0c0000803f0c unknown blend 12 at offset 5
0e010000000200000000 unknown mime 2 at offset 5
0e0100000000ffffffff buffer truncated at offset 10
```

## Review Focus

1. A draw list with an unmatched `RESTORE`/`LAYER_END` must not pop the host's own state (the web player's `setTransform`/`clearRect` state; Flutter asserts when a `CustomPainter` unbalances the save count) → Task 5 `unbalanced_restore_is_noop`, Task 7 `unbalanced_restore_does_not_pop_host_state`, Task 9 `extra restore is ignored and open saves are closed`.
2. A paused or non-animated file with an image: the first frame skips the undecoded image and nothing else asks for a redraw → decode completion must trigger one → Task 7 `image_decode_redraws_a_paused_player`, Task 9 `image decode repaints a paused view`.
3. `invalidate_paths` (hot reload, resize) re-sends `DEFINE_IMAGE` with the same bytes → images must not flicker or re-decode → Task 7 `identical_define_image_does_not_redecode`, Task 9 `identical DEFINE_IMAGE does not re-decode`.
4. The zero-copy WASM view is overwritten or detached by the next WASM call (memory growth) while image bytes are decoded asynchronously → decode copies everything out → Task 3 `decode_copies_out_of_the_input`, Task 11 `view_matches_golden_and_decode_survives_next_draw`.
5. Hand-made buffers with values the core never emits (Canvas2D throws on a stop offset outside [0, 1] or a negative radius and ignores `lineWidth = 0`; Flutter treats width 0 as hairline) → same picture or skip everywhere → Task 5 `hostile_values_are_skipped_or_clamped`, Task 7 `hostile_values_do_not_throw`, Task 9 `hostile values are skipped or clamped`.

---

## File Structure

```
core/crates/vbie-runtime/src/model/path.rs, path_cache.rs, geom/{mod,shapes,measure}.rs   # T1
core/crates/vbie-runtime/src/build/{mod.rs, jpeg.rs}                                      # T2 EXIF strip
fixtures/{images,paint}.vbie.json, fixtures/golden/{images,paint}/** (generated)          # T2
docs/adr/0004-draw-list-v1.md                                                             # T1, T2
fixtures/decode-errors.txt, core/crates/vbie-draw/src/{decoder/tests.rs, debug.rs}        # T3 (Rust oracle tests)
runtimes/web/src/render/decode.ts, runtimes/web/test/decode.test.ts                       # T3
fixtures/debug-num-vectors.txt                                                            # T4 huge-value vectors
runtimes/flutter/lib/src/render/{draw_list.dart (new), debug_dump.dart, path_cache.dart, replay_painter.dart}; decoder.dart deleted  # T4
runtimes/flutter/test/{draw_list_test.dart (replaces decoder_test.dart), replay_painter_test.dart}  # T4, T9
core/crates/vbie-raster/{Cargo.toml, src/{lib.rs, replay.rs, paint.rs, layer.rs, image.rs}, tests/golden_img.rs}  # T5, T6
core/crates/vbie-cli/{Cargo.toml, src/main.rs, tests/cli.rs}                              # T6 render-png
fixtures/golden-img/<dir>/t####.png (generated), fixtures/golden-img/overrides.json, fixtures/README.md  # T6, T8
runtimes/web/src/render/{replay.ts, host.ts}, runtimes/web/test/replay.test.ts            # T7
runtimes/web/{package.json, test/{pixels.ts, conformance.test.ts}}                        # T8
runtimes/flutter/lib/src/render/image_cache.dart, lib/src/api/vbie_view.dart, lib/src/bridge/native_instance.dart  # T9
runtimes/flutter/test/{pixels.dart, conformance_test.dart}                                # T10
core/crates/vbie-wasm/src/lib.rs, runtimes/web/src/{bridge/wasm.ts, player/ticker.ts (replaces loop.ts), api/player.ts}  # T11
runtimes/web/test/{ticker.test.ts (replaces loop.test.ts), player.test.ts, wasm.test.ts}, docs/adr/0005-zero-copy-wasm-draw-list.md  # T11
runtimes/flutter/ios/vbie_flutter/{Package.swift, Sources/vbie_flutter/vbie_flutter.c}, ios/vbie_flutter.podspec, scripts/build-ios.sh  # T12
docs/adr/0002-p0-spike-results.md, .github/workflows/ci.yml                               # T6, T8, T10, T12
examples/web-gallery/{src/App.tsx, src/fixtures.ts, package.json}; copy-fixture.mjs deleted  # T13
examples/flutter-gallery/{lib/main.dart, lib/fixtures.dart, test/fixtures_test.dart, pubspec.yaml, assets/fixtures (symlink)}; assets/bounce.vbie.json deleted  # T13
AGENTS.md, core/AGENTS.md, runtimes/web/AGENTS.md, runtimes/flutter/AGENTS.md            # T4, T6, T7, T9, T11, T12, T13
```

---

### Task 1: Geometry budget enforced during generation; f64 contour lengths

The breaker ruling: one Shape's concatenated geometry was built whole before the budget check (≈ 1 GB RSS from a 3 MB file). Security-relevant; first.

**Files:**
- Modify: `core/crates/vbie-runtime/src/model/path.rs` (`generate`, `geometry`), `core/crates/vbie-runtime/src/path_cache.rs` (`budget` → uses `generate`'s `None`), `core/crates/vbie-runtime/src/geom/{mod.rs, shapes.rs, measure.rs}`, `docs/adr/0004-draw-list-v1.md` (Call 15)
- Test: unit tests in `model/path.rs`, `geom/measure.rs`; existing `tests/effects.rs` budget tests

**Interfaces:**
- Produces: `pub(crate) fn generate(def: &PathDef, floats: &[f32], done: &[Path], budget: usize) -> Option<Path>` — `None` when the path would hold more than `budget` points (geometry: checked before each `extend`, returning without appending; effect: checked after trim/dash); `Some(Path::default())` for a non-finite point as today.
- Produces: `pub(crate) fn length(dx: f32, dy: f32) -> f32` in `geom/mod.rs` = `(f64(dx)² + f64(dy)²).sqrt() as f32`; `shapes::dir` and `measure::dist` call it.
- `PathCache` passes `MAX_POINTS_PER_ARTBOARD - used` and sets `over_budget` on `None` (`new` and `regenerate`); behavior seen from outside is unchanged.

- [ ] **Step 1: Write failing tests**
  - `model/path.rs` `geometry_stops_at_the_budget`: `PathDef` with `Geometry` of three `GeomDef::Rect { w: 0, h: 1, r: 2 }`, floats `[4.0, 4.0, 0.0]` (4 points each) → `generate(&def, &floats, &[], 12).unwrap().points.len() == 12`; `generate(&def, &floats, &[], 11).is_none()`; `generate(&def, &floats, &[], 0).is_none()`.
  - `model/path.rs` `effect_over_budget_is_none`: base path = a 40 × 40 rect (perimeter 160), effect = `Dash` with lengths `[1.0, 1.0]` on it (80 dashes, ≥ 160 points) → `generate(&effect, &floats, &[base], 10).is_none()`; with budget `10_000` → `Some` with more than 10 points.
  - `geom/measure.rs` `huge_line_length_does_not_overflow`: `let len = measure(&line(0., 0., 3e19, 4e19))[0].length();` → `((len - 5e19) / 5e19).abs() < 1e-6` (f32 `dx*dx` overflows to ∞ today, so the contour is dropped and indexing panics).
- [ ] **Step 2:** `cargo test -p vbie-runtime` → FAIL (signature mismatch / empty `measure` result).
- [ ] **Step 3: Implement** the interfaces above. ADR-0004 Call 15, after "is generated empty (FREEd, its paints skipped)", insert: "The budget is enforced while generating: a Shape's geometry stops before the append that would pass the remaining budget, so an over-budget path is never built in memory."
- [ ] **Step 4: Verify**
  - `cargo test --workspace`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → PASS. `git status --porcelain ../fixtures/golden` → empty. If the f64 length moves a trim/dash cut and a golden line changes, regenerate with `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`, confirm every changed number differs by 0.001 at most, and list the files in the commit body.
  - Memory probe (the reviewer's files may be gone; regenerate): `python3 -c "import json;o=[{'type':'Artboard','id':1,'name':'A','width':100,'height':100},{'type':'Shape','id':2,'parentId':1}]+[{'type':'Polygon','id':10+i,'parentId':2,'width':20000,'height':20000,'points':1024,'cornerRadius':5} for i in range(30000)];print(json.dumps({'format':'vbie','version':{'major':1,'minor':0},'objects':o}))" > $SCRATCH/geom2.vbie.json && cargo build --release -p vbie-cli && /usr/bin/time -l target/release/vbie dump $SCRATCH/geom2.vbie.json --time 0 > /dev/null` → `peak memory footprint` below 100 000 000 (was 1 033 749 632).
  - `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --fail-under-lines 90` → PASS.
- [ ] **Step 5: Commit** `fix(runtime): enforce the point budget while generating geometry` (+ Co-Authored-By line).

---

### Task 2: Replay contract pins, EXIF stripping, fixtures for image conformance

**Files:**
- Create: `core/crates/vbie-runtime/src/build/jpeg.rs`
- Modify: `core/crates/vbie-runtime/src/build/mod.rs` (`assets` strips JPEG), `fixtures/images.vbie.json`, `fixtures/paint.vbie.json`, `docs/adr/0004-draw-list-v1.md`
- Generate: `fixtures/golden/{images,paint}/**`
- Test: unit tests in `build/jpeg.rs`; `core/crates/vbie-runtime/tests/instance.rs`

**Interfaces:**
- Produces: `pub(crate) fn strip_exif(bytes: &[u8]) -> Vec<u8>` — walks markers from SOI (`FF D8`); drops every APP1 (`FF E1`) segment whose payload starts with `Exif\0\0`; copies all other segments and, from SOS (`FF DA`) on, the rest verbatim. Input that is not a well-formed marker sequence up to SOS (no SOI, truncated length, length < 2) is returned unchanged.
- Fixtures (inputs, hand-written; their goldens are generated):
  - `images.vbie.json`: add `ImageAsset` id 30, `mime "jpeg"`, `bytes` = base64 of a 16 × 16 baseline JPEG, 4:4:4, quality 95, no APP1, horizontal gradient red → blue (pixel `x` = `(255 − 17x, 0, 17x)`), made with `printf 'P6 16 16 255\n' > $SCRATCH/g.ppm && python3 -c "import sys;sys.stdout.buffer.write(bytes(v for y in range(16) for x in range(16) for v in (255-17*x,0,17*x)))" >> $SCRATCH/g.ppm && cjpeg -quality 95 -sample 1x1 -baseline $SCRATCH/g.ppm > $SCRATCH/g.jpg`; add `Image` id 31, `parentId 1`, `x 230, y 25, width 40, height 40, assetId 30`.
  - `paint.vbie.json`: add a Shape (`x 160, y 300`) with `Rect 120 × 30` and a `Fill` with `LinearGradient startX -60, endX 60` and stops `position 0 color #00FF0000`, `position 1 color #FF0000FF` (transparent red → opaque blue: unpremultiplied interpolation shows purple at the middle, premultiplied shows blue).
- ADR-0004 edits (exact text to add):
  - Debug text paragraph, append: "The text is lossy (3 decimals, clamped); the `.bin` is authoritative, and two draw lists with equal text may differ in bytes."
  - Replay rules, new first bullet **State stack** with Call 3's wording.
  - Images bullet, append: "`DEFINE_IMAGE` with bytes identical to the held image is a no-op (no re-decode). EXIF orientation never reaches a platform: the core removes APP1 `Exif` segments from JPEG assets at load (browsers and Flutter would otherwise apply it)."
  - New bullet **Values the core never emits** with Call 7's wording.
  - Known limitations, add: "Gradient interpolation relies on the platforms' native unpremultiplied interpolation (HTML canvas spec, Skia, tiny-skia). Flutter's Impeller backend is not exercised by `flutter test`; check it on device."

- [ ] **Step 1: Write failing tests**
  - `jpeg.rs` `strips_exif_app1_only`: input `FFD8 | FFE0 0007 'JFIF\0' | FFE1 000A 'Exif\0\0' 00 00 | FFDB 0004 00 00 | FFDA 0002 11 22 FFD9` → output equals the input without the 12-byte `FFE1` segment.
  - `jpeg.rs` `keeps_non_exif_app1`: an APP1 starting `http://ns.adobe.com/xap/1.0/\0` is kept byte for byte.
  - `jpeg.rs` `malformed_is_unchanged`: `[0xff, 0xd8, 0xff]`, `[0x89, 0x50]`, `FFD8 FFE1 00` (truncated length), `FFD8 FFE1 0001` (length < 2) → returned unchanged.
  - `tests/instance.rs` `jpeg_asset_is_emitted_without_exif`: a JSON file with an ImageAsset (`mime jpeg`, bytes of the `strips_exif_app1_only` input) and an Image → the first draw's `DEFINE_IMAGE` bytes equal the stripped bytes.
- [ ] **Step 2:** `cargo test -p vbie-runtime` → FAIL (`strip_exif` not defined).
- [ ] **Step 3: Implement** `strip_exif`; `assets` applies it when the mime is `Jpeg`. Edit the two fixtures and the ADR. Regenerate: `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`.
- [ ] **Step 4: Verify**
  - `cargo test --workspace`, clippy, fmt → PASS. `git status --porcelain ../fixtures/golden` lists only `golden/images/` and `golden/paint/`; `fixtures/golden/images/t0000.txt` contains `DEFINE_IMAGE 2 jpeg <n>` with `<n>` = the JPEG's byte length, and `paint/t0000.txt` a `FILL_LINEAR` with `0.000 0x00ff0000 1.000 0xff0000ff`.
  - `cargo run -p vbie-cli -- validate ../fixtures/images.vbie.json` and `.../paint.vbie.json` → `ok: …`.
- [ ] **Step 5: Commit** `feat(runtime): strip EXIF from JPEG assets and pin the remaining replay rules` (+ Co-Authored-By line).

---

### Task 3: TS decoder and debug text for draw list v1

**Files:**
- Create: `fixtures/decode-errors.txt` (content in Contracts)
- Modify: `runtimes/web/src/render/decode.ts`, `runtimes/web/src/render/replay.ts` (only the `fillSolid` → `fill` rename so it compiles), `core/crates/vbie-draw/src/decoder/tests.rs`, `core/crates/vbie-draw/src/debug.rs`
- Test: `runtimes/web/test/decode.test.ts`, `runtimes/web/test/replay.test.ts` (rename only)

**Interfaces:**
- Produces (`render/decode.ts`):
  ```ts
  export type Matrix = [number, number, number, number, number, number];
  export interface Stop { position: number; argb: number }
  export type Paint =
    | { kind: 'solid'; argb: number }
    | { kind: 'linear'; x0: number; y0: number; x1: number; y1: number; stops: Stop[] }
    | { kind: 'radial'; cx: number; cy: number; radius: number; stops: Stop[] };
  export type Command =
    | { op: 'definePath' | 'updatePath'; id: number; verbs: Uint8Array; points: Float32Array }
    | { op: 'freePath'; id: number }
    | { op: 'save' } | { op: 'restore' } | { op: 'layerEnd' }
    | { op: 'transform'; m: Matrix }
    | { op: 'clipPath'; pathId: number; rule: 0 | 1; m: Matrix }
    | { op: 'fill'; pathId: number; rule: 0 | 1; paint: Paint }          // FILL_SOLID / LINEAR / RADIAL
    | { op: 'stroke'; pathId: number; thickness: number; cap: 0 | 1 | 2; join: 0 | 1 | 2; miterLimit: number; paint: Paint }
    | { op: 'layerBegin'; opacity: number; blend: number }               // 0..11
    | { op: 'defineImage'; id: number; mime: 0 | 1; bytes: Uint8Array }
    | { op: 'image'; id: number; x: number; y: number; width: number; height: number; opacity: number };
  export class DecodeError extends Error {}                              // message = Rust Display
  export function decode(bytes: Uint8Array): Command[];                  // copies verbs, points, image bytes
  export function formatNum(v: number): string;                          // Contracts table
  export function debugDump(cmds: Command[]): string;
  ```
  Every read goes through one bounds check that throws `buffer truncated at offset <cursor before the read>`, in Rust's read order (so offsets match). Enum bytes are checked where Rust checks them.

- [ ] **Step 1: Write failing tests**
  - Rust (oracle) `decoder/tests.rs` `shared_error_vectors`: every line of `fixtures/decode-errors.txt` → `decode(&hex).unwrap_err().to_string() == message`. `debug.rs` `debug_dump_short_points`: bytes `01 01000000 02000000 00 02 02000000 0000803f 00000040 00004040 00008040` decode and dump to `DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000\n`.
  - TS `contract_matches_rust`: `debugDump(decode(fixtures/golden/contract/drawlist.bin))` equals `drawlist.txt`.
  - TS `goldens_match_rust %s`: every `fixtures/golden/<dir>/*.bin` except `contract` (listed with `readdirSync`) dumps to its `.txt`; the case list has exactly 80 entries.
  - TS `errors_match_rust`: each vector throws a `DecodeError` whose `message` equals the vector's text.
  - TS `short_points_dump_like_rust`: the bytes above → `DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000\n`.
  - TS `formatNum_clamps_like_rust`: `formatNum(3.4028234663852886e38) === '9007199254740.991'`, `formatNum(-Infinity) === '-9007199254740.991'`, `formatNum(NaN) === '0.000'`, `formatNum(9000000159744) === '9000000159744.000'`.
  - TS `decode_copies_out_of_the_input`: decode a copy of the contract bytes, `fill(0)` the copy, dump still equals `drawlist.txt`.
- [ ] **Step 2:** `cargo test -p vbie-draw` → PASS (oracle; a failing vector is a typo in the vector). `pnpm --filter @vbie/web test` → FAIL (`unknown opcode 0x06`, missing `DecodeError`).
- [ ] **Step 3: Implement** `decode.ts` per the interfaces and the Contracts debug-number row; FILL_SOLID prints `FILL_SOLID <id> 0x<argb8> <rule>`, linear/radial fills `FILL_LINEAR|FILL_RADIAL <id> <rule> …`, stroke paints `solid 0x… | linear … | radial …` exactly as ADR-0004. In `replay.ts` handle `fill` with `paint.kind === 'solid'` only (Task 7 does the rest).
- [ ] **Step 4: Verify** `cargo test -p vbie-draw`; `pnpm --filter @vbie/web test`, `pnpm --filter @vbie/web exec tsc --noEmit`, `pnpm --filter @vbie/web lint` → PASS.
- [ ] **Step 5: Commit** `feat(web): decode draw list v1 with Rust-identical debug text and errors` (+ Co-Authored-By line).

---

### Task 4: Dart draw-list walker, debug text, P0 replay on the walker

**Files:**
- Create: `runtimes/flutter/lib/src/render/draw_list.dart`, `runtimes/flutter/test/draw_list_test.dart`
- Modify: `runtimes/flutter/lib/src/render/{debug_dump.dart, path_cache.dart, replay_painter.dart}`, `runtimes/flutter/test/replay_painter_test.dart`, `fixtures/debug-num-vectors.txt`, `core/crates/vbie-draw/src/debug.rs` (drop `huge_values_clamp_to_the_exact_integer_range`), `runtimes/web/test/decode.test.ts` (drop `formatNum_clamps_like_rust`), `runtimes/flutter/AGENTS.md`
- Delete: `runtimes/flutter/lib/src/render/decoder.dart`, `runtimes/flutter/test/decoder_test.dart`

**Interfaces:**
- Produces (`render/draw_list.dart`):
  ```dart
  /// Reused by the walker for every path; valid only during the sink call.
  final class PathView { int get verbCount; int verb(int i); int get pointCount; double x(int i); double y(int i); }
  /// Reused for every paint. kind 0 solid (argb); 1 linear (x0, y0, x1, y1); 2 radial (x0, y0 = center, radius).
  final class PaintView { int get kind; int get argb; double get x0; double get y0; double get x1; double get y1; double get radius;
    int get stopCount; double stopPosition(int i); int stopArgb(int i); }
  abstract interface class DrawListSink {
    void definePath(int id, PathView path);
    void updatePath(int id, PathView path);
    void freePath(int id);
    void save();
    void restore();
    void transform(double a, double b, double c, double d, double tx, double ty);
    void clipPath(int pathId, int rule, double a, double b, double c, double d, double tx, double ty);
    void fill(int pathId, int rule, PaintView paint);
    void stroke(int pathId, double thickness, int cap, int join, double miterLimit, PaintView paint);
    void layerBegin(double opacity, int blend);
    void layerEnd();
    void defineImage(int id, int mime, Uint8List bytes); // a view into the input: copy to keep
    void image(int id, double x, double y, double width, double height, double opacity);
  }
  /// Calls [sink] once per command. Throws [FormatException] whose message is the Rust
  /// DecodeError Display; commands before the malformed one have been delivered.
  void walkDrawList(Uint8List bytes, DrawListSink sink);
  ```
- Produces: `String debugDump(Uint8List bytes)` (a private sink; Contracts debug-number row for Dart) and `String formatNum(double v)`.
- Produces: `PathCache.define(int id, PathView path)` (up to the first short verb), `PathCache.free(int id)`, `Path? operator [](int id)`, `clear()`.
- Produces (temporary until Task 9): `void replay(Canvas canvas, Uint8List drawList, PathCache paths)` over a sink that handles the P0 ops (paths, save/restore, transform, solid fill) and ignores the rest; `ReplayPainter` calls it.

- [ ] **Step 1: Write failing tests**
  - `draw_list_test.dart` `contract matches rust`, `goldens match rust` (all 80 `.bin`/`.txt` pairs except `contract`; assert the count is 80), `errors match rust` (each `decode-errors.txt` vector → `FormatException` with `message` equal to the text), `short points dump like rust` (same bytes and text as Task 3), `formatNum matches shared vectors`.
  - `fixtures/debug-num-vectors.txt`: append under `# clamp to ±(2^53 − 1); NaN -> 0`: `7f7fffff 9007199254740.991`, `ff7fffff -9007199254740.991`, `5a0e1bca 9007199254740.991`, `7f800000 9007199254740.991`, `ff800000 -9007199254740.991`, `7fc00000 0.000`, `5502f79d 9000000159744.000`.
  - `replay_painter_test.dart`: the existing four tests rewritten for the walker (`golden(t)` returns bytes); `DefinePath with too few points` becomes `a path stops at the first verb that lacks points` (verbs `M L L C`, points `(0,0) (4,0) (4,4) (9,9)` → `cache[1]!.getBounds() == Rect.fromLTRB(0, 0, 4, 4)`; using the lone point would give `(0, 0, 9, 9)`).
- [ ] **Step 2:** `fvm flutter test` → FAIL (`walkDrawList` missing; Dart `formatNum` throws `UnsupportedError` on the NaN/∞ vectors).
- [ ] **Step 3: Implement** the interfaces; the walker keeps one `ByteData` view, one `PathView` and one `PaintView`. Delete `decoder.dart`. `runtimes/flutter/AGENTS.md`: replace the `decoder.dart` line with `draw_list.dart` (walker + sink, no per-frame objects) and add the enum rule (Call 18).
- [ ] **Step 4: Verify** in `runtimes/flutter`: `fvm flutter test`, `fvm dart analyze --fatal-infos`, `fvm dart format --set-exit-if-changed lib test` → PASS; `cargo test -p vbie-draw` and `pnpm --filter @vbie/web test` → PASS (vectors now shared).
- [ ] **Step 5: Commit** `feat(flutter): walk draw list v1 without per-frame objects` (+ Co-Authored-By line).

---

### Task 5: `vbie-raster` — paths, transforms, fills, gradients, strokes, clips

**Files:**
- Create: `core/crates/vbie-raster/{Cargo.toml, src/lib.rs, src/replay.rs, src/paint.rs}`
- Modify: `core/Cargo.toml` (member), `core/Cargo.lock`
- Test: unit tests in `src/replay.rs`

**Interfaces:**
- `Cargo.toml`: `vbie-draw = { path = "../vbie-draw" }`, `tiny-skia = { version = "=0.12.0", default-features = false, features = ["std", "png-format"] }`, `thiserror.workspace = true`, `[lints] workspace = true`.
- Produces:
  ```rust
  pub const MAX_SIDE: u32 = 8192;
  #[derive(Debug, thiserror::Error)]
  pub enum RasterError {
      #[error(transparent)] Decode(#[from] vbie_draw::DecodeError),
      #[error("size {width}x{height} is outside 1..={MAX_SIDE}")] Size { width: u32, height: u32 },
  }
  /// Replays a whole draw list (decoded first; Rust decoding is all-or-nothing) per ADR-0004.
  pub fn render(draw_list: &[u8], width: u32, height: u32) -> Result<tiny_skia::Pixmap, RasterError>;
  ```
  Semantics: Contracts replay table, tiny-skia column. In this task LAYER_*, DEFINE_IMAGE and IMAGE are accepted and ignored (Task 6). If 0.12.0's gradient constructors differ from 0.11's, follow docs.rs/tiny-skia/0.12.0 while keeping focal = center and inner radius 0.

- [ ] **Step 1: Write failing tests** (draw lists built with `vbie_draw::Encoder`; `px(x, y)` = `pixmap.pixel(x, y)` premultiplied RGBA)
  - `fills_solid_rect`: `define_path(1, Path::rect(10, 10))`, `save`, `transform(1,0,0,1,10,10)`, `fill_solid(1, 0xff3b5bdb, NonZero)`, `restore` at 20 × 20 → `px(10,10) == (0x3b, 0x5b, 0xdb, 0xff)`, `px(1,1) == (0,0,0,0)`.
  - `evenodd_leaves_the_hole`: one path with a 20 × 20 and a 10 × 10 rect, both centered at (15, 15) on 30 × 30, evenodd → `px(15,15).alpha() == 0`, `px(7,15).alpha() == 255`; nonzero → both 255.
  - `linear_gradient_pads_and_interpolates_unpremultiplied`: 100 × 1, rect covering it, `fill_linear(… [25, 0] → [75, 0], stops (0, 0x00ff0000), (1, 0xff0000ff))` → `px(10,0) == (0,0,0,0)`; `px(90,0) == (0,0,255,255)`; `px(50,0).red()` in `60..=68` (premultiplied interpolation would give 0).
  - `radial_gradient_center_and_pad`: 40 × 40, center (20,20) radius 10, stops `0xffffffff` → `0xff000000` → `px(20,20)` channels ≥ 240; `px(2,2) == (0,0,0,255)`.
  - `stroke_cap_and_zero_thickness`: horizontal line (5,10)→(15,10) on 20 × 20, thickness 4: butt → `px(16,10).alpha() == 0`; square → 255; thickness 0 → every pixel transparent.
  - `clip_intersects_and_restore_drops_it`: `save`, clip to the left half (rect 10 × 20 at (5,10)), fill whole 20 × 20 → `px(15,10).alpha() == 0`, `px(5,10).alpha() == 255`; `restore`, fill again → `px(15,10).alpha() == 255`.
  - `path_lifecycle`: fill with an unknown id → nothing; `update_path` on an unknown id then fill → drawn; `free_path` then fill → nothing.
  - `unbalanced_restore_is_noop`: `restore, restore, fill` → drawn, no panic.
  - `short_points_path_builds_prefix`: verbs `M L L C`, points `(0,0) (20,0) (20,20) (1,19)` on 20 × 20 → the triangle `M L L` fills (`px(18,5).alpha() == 255`), the C is dropped (`px(2,17).alpha() == 0`).
  - `hostile_values_are_skipped_or_clamped`: stroke thickness NaN → nothing; linear fill with 1 stop → nothing; radial radius −1 → nothing; stop position 7 treated as 1.
  - `size_and_decode_errors`: `render(&[], 0, 10)` and `render(&[], 8193, 1)` → `Err(Size { .. })`; `render(&[0x7f], 1, 1)` → `Err(Decode(UnknownOpcode { offset: 0, opcode: 0x7f }))`.
- [ ] **Step 2:** `cargo test -p vbie-raster` → FAIL (crate empty).
- [ ] **Step 3: Implement** `render` and the replay state (`ctm`, `clip: Option<Mask>`, save stack, path map) in `replay.rs`; color and gradient conversion in `paint.rs`.
- [ ] **Step 4: Verify** `cargo test -p vbie-raster`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → PASS; `cargo llvm-cov --package vbie-raster --fail-under-lines 90` → PASS.
- [ ] **Step 5: Commit** `feat(raster): reference renderer for paths, paint and clips` (+ Co-Authored-By line).

---

### Task 6: `vbie-raster` layers and images; `vbie render-png`; image goldens

**Files:**
- Create: `core/crates/vbie-raster/src/{layer.rs, image.rs}`, `core/crates/vbie-raster/tests/golden_img.rs`, `fixtures/golden-img/<dir>/t{0000,0250,0500,1000}.png` (generated), `fixtures/golden-img/overrides.json` (`{}`), `fixtures/README.md`
- Modify: `core/crates/vbie-raster/{Cargo.toml (jpeg-decoder = { version = "=0.3.2", default-features = false }), src/replay.rs}`, `core/crates/vbie-cli/{Cargo.toml, src/main.rs}`, `core/crates/vbie-cli/tests/cli.rs`, `.github/workflows/ci.yml` (coverage list + `--package vbie-raster`), `AGENTS.md`, `core/AGENTS.md`

**Interfaces:**
- Consumes: Task 5 `render`, `RasterError`, `MAX_SIDE`.
- Layers and images per the Contracts table. Image decoding: PNG with `Pixmap::decode_png` (png's default 64 MiB limit); JPEG with `jpeg_decoder::Decoder` and `set_max_decoding_buffer_size(64 << 20)`; `RGB24` and `L8` converted to RGBA, any other pixel format or error = decode failure (IMAGE skipped).
- CLI: `["render-png", path, "--time", t, "--size", s, "--out", out]` → load, fresh instance advanced by `t`, draw at `Viewport { width, height, fit: Contain }`, `render`, `encode_png`, write. `s` = `<w>x<h>` integers in `1..=MAX_SIDE`, else usage (exit 2). Usage line gains ` | render-png <file> --time <s> --size WxH --out <png>`.
- Image goldens test: `const SIZES: &[(&str, u32, u32)] = &[("animation", 400, 400), ("bounce", 200, 200), ("clip", 320, 240), ("effects", 400, 400), ("groups", 400, 400), ("images", 320, 160), ("kitchen-sink", 400, 400), ("kitchen-sink-B", 200, 200), ("paint", 320, 320), ("shapes", 320, 320)]` (the artboard sizes the `.bin` goldens were drawn at). Written with `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img`.
- `fixtures/README.md` sections: fixtures and artboards; draw-list goldens (how written); image goldens (Call 12, how written); conformance rule (Call 13, render protocol); `## Image tolerance overrides` with the line `None.`

- [ ] **Step 1: Write failing tests**
  - `layer_opacity_composites_once`: two overlapping opaque red rects inside `layer_begin(0.5, Normal)`/`layer_end` → overlap alpha in `127..=128` (not 191).
  - `layer_multiply_blend`: backdrop fill `0xff808080`, then a layer `Multiply` with a fill `0xff808080` → each color channel in `63..=65`.
  - `layer_end_restores_transform_and_clip`: inside a layer `transform(1,0,0,1,100,100)` and a clip to a 1 × 1 rect, `layer_end`, then fill the full 20 × 20 rect → `px(10,10).alpha() == 255`.
  - `open_entries_are_closed_at_end`: `layer_begin(0.5, Normal)`, fill, no `layer_end` → filled pixel alpha in `127..=128`.
  - `png_image_draws_stretched_bilinear`: a 2 × 1 PNG (red, blue; made with `Pixmap::encode_png`), `define_image(1, Png, …)`, `image(1, [0, 0, 20, 10], 1.0)` → `px(1,5)` red ≥ 200, `px(18,5)` blue ≥ 200, `px(10,5)` red and blue both ≥ 60; with opacity 0.5 → `px(1,5).alpha()` in `127..=128`.
  - `images_fixture_draws_png_and_jpeg`: render `fixtures/golden/images/t0000.bin` at 320 × 160 → `px(230,25).alpha() == 255` and `|red − blue| < 40` (JPEG gradient middle); `px(25,45).alpha()` in `125..=130` and red > blue (opaque red corner of the 2 × 2 PNG at opacity 0.5).
  - `bad_image_bytes_are_skipped`: `render(contract drawlist.bin, 64, 64)` → `Ok` (its image bytes are not decodable).
  - `identical_define_image_keeps_image`: define twice with the same bytes, then `image` → drawn.
  - `tests/golden_img.rs` `images_match_goldens`: for each `SIZES` entry and time, `render(golden/<dir>/t####.bin, w, h)` pixels equal `Pixmap::decode_png(golden-img/<dir>/t####.png)` pixels exactly; the set of dirs under `fixtures/golden-img/` (ignoring `overrides.json`) equals the `SIZES` names.
  - `cli.rs` `render_png_matches_golden`: `vbie render-png ../fixtures/bounce.vbie.json --time 0.5 --size 200x200 --out <tmp>` → exit 0; decoded pixels equal `fixtures/golden-img/bounce/t0500.png`. `render_png_rejects_bad_size`: `--size 0x10` and `--size 10` → exit 2.
- [ ] **Step 2:** `cargo test -p vbie-raster -p vbie-cli` → FAIL.
- [ ] **Step 3: Implement**, then `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img`; open a few PNGs (bounce, clip, paint, images) to check they look right. Docs: root `AGENTS.md` (repo map: `vbie-raster`, `fixtures/golden-img/`; layer rule `vbie-raster -> vbie-draw`, `vbie-cli -> … vbie-raster`; command `render-png`; coverage command adds `--package vbie-raster`), `core/AGENTS.md` (layer list), CI coverage step.
- [ ] **Step 4: Verify** `cargo test --workspace` (golden test passes without the env var), clippy, fmt, `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --fail-under-lines 90` → PASS; `ls ../fixtures/golden-img/*/t*.png | wc -l` → `40`.
- [ ] **Step 5: Commit** `feat(raster): layers, images, render-png and image goldens` (+ Co-Authored-By line).

---

### Task 7: TS replay of draw list v1 on Canvas2D

**Files:**
- Create: `runtimes/web/src/render/host.ts`
- Modify: `runtimes/web/src/render/replay.ts`, `runtimes/web/src/api/player.ts`, `runtimes/web/AGENTS.md`
- Test: `runtimes/web/test/replay.test.ts`, `runtimes/web/test/player.test.ts`

**Interfaces:**
- Consumes: Task 3 `Command`, `Paint`.
- Produces (`render/replay.ts`):
  ```ts
  export type Ctx2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
  export interface ReplayHost {
    /** A transparent 2D context of this pixel size, used for LAYER_BEGIN. */
    createLayer(width: number, height: number): Ctx2D;
    decodeImage(bytes: Uint8Array, mime: 'png' | 'jpeg'): Promise<CanvasImageSource>;
  }
  export class Replayer {
    constructor(host: ReplayHost, onImageDecoded?: () => void);
    replay(ctx: Ctx2D, cmds: Command[]): void;   // Contracts table, Canvas2D column; closes open entries
    imagesReady(): Promise<void>;                  // settles when no decode is pending
    clear(): void;                                 // drops paths, images, layers
  }
  ```
  `PathCache` and the image cache become private to this module. Layer size = `ctx.canvas.width/height`.
- Produces (`render/host.ts`): `export const browserHost: ReplayHost` — `createLayer` = `new OffscreenCanvas(w, h).getContext('2d')` (throw `Error('2d context unavailable')` if null); `decodeImage` = `createImageBitmap(new Blob([bytes], { type: \`image/${mime}\` }))`.
- Player: holds `new Replayer(browserHost, () => { this.dirty = true; if (!this.playing) this.render(); })`; `destroy` calls `clear()`.

- [ ] **Step 1: Write failing tests** (a recording fake ctx: methods push `[name, ...args]`, property sets push `['set', name, value]`; `createLinearGradient`/`createRadialGradient` return objects recording `addColorStop`; a fake host whose `createLayer` returns another recording ctx with `canvas: { width, height }`)
  - `replays_bounce_t0500` (existing expectations, new API).
  - `fill_linear_builds_the_gradient`: FILL_LINEAR from the contract → `createLinearGradient(0, 0, 10, 0)`, stops `[0, 'rgba(255,0,0,1)']`, `[1, 'rgba(0,0,255,0.5019607843137255)']`, then `fill(path, 'nonzero')`.
  - `stroke_sets_every_style_field`: contract STROKE 2 → sets `lineWidth 1.5`, `lineCap 'round'`, `lineJoin 'round'`, `miterLimit 4`, then `stroke`.
  - `clip_applies_matrix_then_restores_transform`: calls in order `getTransform`, `transform(1,0,0,1,0.5,-0.5)`, `clip(path, 'evenodd')`, `setTransform(…saved)`.
  - `layer_composites_into_parent`: `layerBegin(0.5, 1)`, fill, `layerEnd` → layer ctx gets `save` and the fill; parent gets `save`, `setTransform(1,0,0,1,0,0)`, `set globalAlpha 0.5`, `set globalCompositeOperation 'multiply'`, `drawImage(layer.canvas, 0, 0)`, `restore`; a second frame reuses the same layer ctx (`createLayer` called once).
  - `unbalanced_restore_does_not_pop_host_state`: `[restore, layerEnd]` → no `restore` call on ctx.
  - `open_entries_are_closed_at_end`: `[save, layerBegin(1, 0)]` → layer composited, then one `ctx.restore`.
  - `image_skipped_until_decoded_then_drawn`: host `decodeImage` returns a deferred promise; first replay → no `drawImage`; resolve; `await imagesReady()` → `onImageDecoded` called once; second replay → `set globalAlpha 0.75`, `set imageSmoothingQuality 'low'`, `drawImage(img, -5, -5, 10, 10)`.
  - `identical_define_image_does_not_redecode` (two identical DEFINE_IMAGE → `decodeImage` called once; different bytes → twice) and `failed_decode_is_skipped` (rejecting promise → no `drawImage`, `imagesReady` resolves).
  - `hostile_values_do_not_throw`: stop position 2 and NaN → `addColorStop(1, …)` and `addColorStop(0, …)`; radial radius −1, stroke thickness 0, image width 0, LAYER_BEGIN opacity 3 (→ `globalAlpha 1`) → no throw, nothing drawn for the skipped ones.
  - `player.test.ts` `image_decode_redraws_a_paused_player`: paused player, the mocked `Replayer`'s `onImageDecoded` callback → one more `draw` call.
- [ ] **Step 2:** `pnpm --filter @vbie/web test` → FAIL.
- [ ] **Step 3: Implement** per the Contracts table and Calls 3, 6, 7. `runtimes/web/AGENTS.md`: `src/render/` replays draw list v1 (ADR-0004); `host.ts` is the browser host.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/web test`, `exec tsc --noEmit`, `lint`; `pnpm --filter @vbie/react test` → PASS.
- [ ] **Step 5: Commit** `feat(web): replay draw list v1 on Canvas2D` (+ Co-Authored-By line).

---

### Task 8: TS image conformance with `@napi-rs/canvas`

**Files:**
- Create: `runtimes/web/test/pixels.ts`, `runtimes/web/test/conformance.test.ts`
- Modify: `runtimes/web/package.json` (`"@napi-rs/canvas": "1.2.0"` in devDependencies), `pnpm-lock.yaml`, `.gitignore` (`runtimes/web/test-output/`), `.github/workflows/ci.yml` (web step `pnpm --filter @vbie/web test` renamed `Web unit tests and image conformance`)

**Interfaces:**
- Consumes: Task 7 `Replayer`, `ReplayHost`; Task 6 goldens and `overrides.json`.
- Produces (`test/pixels.ts`):
  ```ts
  export interface Tolerance { maxChannelDiff: number; maxBeyondPermille: number }
  export const DEFAULT_TOLERANCE: Tolerance = { maxChannelDiff: 8, maxBeyondPermille: 5 };
  /** Straight RGBA8 in; compares premultiplied (c * a + 127) / 255 floored. */
  export function countBeyond(a: Uint8ClampedArray, b: Uint8ClampedArray, maxChannelDiff: number): number;
  export function passes(beyond: number, width: number, height: number, t: Tolerance): boolean; // beyond * 1000 <= permille * w * h
  export function tolerance(dir: string): Tolerance; // overrides.json entry or DEFAULT_TOLERANCE
  ```
- Test host: `createLayer = (w, h) => createCanvas(w, h).getContext('2d')`, `decodeImage = (b) => loadImage(Buffer.from(b))`; `globalThis.Path2D = Path2D` from `@napi-rs/canvas` (casts through `unknown`).

- [ ] **Step 1: Write failing tests**
  - `pixels_count_beyond`: identical 2-pixel arrays → 0; one channel off by 8 → 0; by 9 → 1; `[255,0,0,0]` vs `[0,0,0,0]` (invisible) → 0; `[255,0,0,128]` vs `[0,0,0,128]` → 1.
  - `pixels_passes`: 200 × 200 with `beyond` 200 → true, 201 → false (default tolerance).
  - `%s %s matches the reference` (one case per golden PNG, 40 cases): render protocol from Contracts; `getImageData` of the result and of the golden drawn 1:1 on a fresh canvas; `expect(passes(beyond, w, h, tolerance(dir)), \`${beyond} pixels beyond\`).toBe(true)`; on failure write the rendered PNG to `runtimes/web/test-output/<dir>-<t>.png`.
  - `overrides_are_documented`: every key of `overrides.json` appears as a line starting `- \`<key>\`` under `## Image tolerance overrides` in `fixtures/README.md`.
- [ ] **Step 2:** `pnpm install && pnpm --filter @vbie/web test` → FAIL (module `./pixels` missing).
- [ ] **Step 3: Implement.** If a fixture fails only on anti-aliased edges, add an override with a reason to `overrides.json` and the README; anything else is a replay bug to fix in `replay.ts`.
- [ ] **Step 4: Verify** `pnpm --filter @vbie/web test` → all 40 conformance cases PASS; `exec tsc --noEmit`, `lint` → clean.
- [ ] **Step 5: Commit** `test(web): image conformance against the reference renderer` (+ Co-Authored-By line).

---

### Task 9: Dart replay of draw list v1 on dart:ui

**Files:**
- Create: `runtimes/flutter/lib/src/render/image_cache.dart`
- Modify: `runtimes/flutter/lib/src/render/{replay_painter.dart, path_cache.dart}`, `runtimes/flutter/lib/src/bridge/native_instance.dart` (`drawList` returns `buf.ptr.asTypedList(buf.len)`, documented "valid until the next `drawList` or `dispose`"), `runtimes/flutter/lib/src/api/vbie_view.dart`, `runtimes/flutter/AGENTS.md`
- Test: `runtimes/flutter/test/replay_painter_test.dart`, `runtimes/flutter/test/vbie_view_test.dart`

**Interfaces:**
- Consumes: Task 4 `walkDrawList`, `DrawListSink`, `PathView`, `PaintView`, `PathCache`.
- Produces:
  ```dart
  class VbieImageCache {
    VbieImageCache({void Function()? onDecoded, Future<ui.Image> Function(Uint8List bytes)? decode}); // default: instantiateImageCodec → first frame
    void define(int id, int mime, Uint8List bytes); // copies; identical bytes → no-op; replaces (disposes) otherwise
    ui.Image? operator [](int id);                   // null until decoded or after a failure
    Future<void> get ready;                          // completes when no decode is pending
    void dispose();
  }
  /// Replays [drawList] (Contracts table, dart:ui column). Saves/layers above the
  /// canvas's starting depth only; restores to it at the end.
  void replay(Canvas canvas, Uint8List drawList, PathCache paths, VbieImageCache images);
  class ReplayPainter extends CustomPainter {
    ReplayPainter({required Uint8List Function(Size size) drawList, required PathCache paths,
        required VbieImageCache images, required super.repaint});
  }
  ```
- `VbieView`: `_images = VbieImageCache(onDecoded: () => _frame.value++)`; `_resetCache` disposes and recreates it before `invalidatePaths`; `dispose` disposes it.

- [ ] **Step 1: Write failing tests** (real canvas = `PictureRecorder` → `toImage` → `toByteData(format: ImageByteFormat.rawRgba)`; spy canvas = `noSuchMethod` recorder)
  - `layer composites with opacity once`: two overlapping opaque rects in `LAYER_BEGIN 0.5 normal` → overlap alpha in `127..128`.
  - `linear gradient interpolates unpremultiplied`: same input as Task 5's test → premultiplied red at x 50 in `60..68`.
  - `extra restore is ignored and open saves are closed`: spy canvas, bytes `[RESTORE, LAYER_END, SAVE, LAYER_BEGIN 1 normal]` → no `#restore` before `#save`; ends with `#restoreToCount`.
  - `clip uses the path matrix and anti-aliasing`: spy canvas records `#clipPath` with `doAntiAlias: true`.
  - `image skipped until decoded then drawn with FilterQuality.low`: a 2 × 1 PNG made with `toByteData(format: ImageByteFormat.png)`; first replay → no `#drawImageRect`; `await images.ready`; `onDecoded` called once; second replay on a real canvas → pixel at the image's left quarter is red-dominant.
  - `identical DEFINE_IMAGE does not re-decode`: injected `decode` counts calls → 1 for identical bytes, 2 for different bytes; a throwing `decode` → `images[1] == null`, `ready` completes.
  - `hostile values are skipped or clamped`: stroke thickness 0, gradient with 1 stop, radial radius −1, image width 0, stop position 2 → no throw; spy canvas records no `#drawPath`/`#drawImageRect` for the skipped ones.
  - `vbie_view_test.dart` `image decode repaints a paused view` (native; skipped without `VBIE_FFI_LIB`): `images.vbie.json`, controller paused after the first frame; record `debugSymmetricPaintCount + debugAsymmetricPaintCount` of the view's `RenderRepaintBoundary`; `await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 200)))`, `pump` → the count increased.
- [ ] **Step 2:** `fvm flutter test` → FAIL.
- [ ] **Step 3: Implement** per the Contracts table; one reused `Paint` and one reused `Float64List(16)` per sink; gradients via `ui.Gradient.linear/radial(…, TileMode.clamp)`; depth counter for Call 3. AGENTS.md: `image_cache.dart`; `drawList` is a view.
- [ ] **Step 4: Verify** in `runtimes/flutter`: `VBIE_FFI_LIB=$PWD/../../core/target/release/libvbie_ffi.dylib fvm flutter test` (after `cargo build -p vbie-ffi --release` in `core/`), `fvm dart analyze --fatal-infos`, `fvm dart format --set-exit-if-changed lib test` → PASS.
- [ ] **Step 5: Commit** `feat(flutter): replay draw list v1 on dart:ui` (+ Co-Authored-By line).

---

### Task 10: Dart image conformance

**Files:**
- Create: `runtimes/flutter/test/pixels.dart`, `runtimes/flutter/test/conformance_test.dart`
- Modify: `.github/workflows/ci.yml` (flutter step `Plugin tests and analysis` renamed `Plugin tests, image conformance and analysis`)

**Interfaces:**
- Consumes: Task 9 `replay`, `PathCache`, `VbieImageCache`; Task 6 goldens and `overrides.json`.
- Produces (`test/pixels.dart`), same semantics as Task 8:
  ```dart
  typedef Tolerance = ({int maxChannelDiff, int maxBeyondPermille});
  const defaultTolerance = (maxChannelDiff: 8, maxBeyondPermille: 5);
  int countBeyond(Uint8List a, Uint8List b, int maxChannelDiff); // straight RGBA8 in, premultiplied compare
  bool passes(int beyond, int width, int height, Tolerance t);
  Tolerance tolerance(String dir);
  ```
- Readback: `ImageByteFormat.rawStraightRgba` for both the rendered `Picture.toImage(w, h)` and the golden decoded with `instantiateImageCodec`.

- [ ] **Step 1: Write failing tests**: `pixels count beyond` and `pixels passes` with Task 8's exact numbers; `<dir> <t> matches the reference` for each of the 40 PNGs (plain `test`, not `testWidgets`, so codecs decode), reason `'$beyond pixels beyond'`.
- [ ] **Step 2:** `fvm flutter test test/conformance_test.dart` → FAIL (`pixels.dart` missing).
- [ ] **Step 3: Implement.** Overrides only as in Task 8 Step 3 (documented in README).
- [ ] **Step 4: Verify** `fvm flutter test` (all), `fvm dart analyze --fatal-infos`, `fvm dart format --set-exit-if-changed lib test` → PASS; `pnpm --filter @vbie/web test` still PASS if an override was added.
- [ ] **Step 5: Commit** `test(flutter): image conformance against the reference renderer` (+ Co-Authored-By line).

---

### Task 11: Web P0 debt — shared ticker, zero-copy WASM draw list, ADR-0005

**Files:**
- Create: `runtimes/web/src/player/ticker.ts`, `runtimes/web/test/ticker.test.ts`, `runtimes/web/test/wasm.test.ts`, `docs/adr/0005-zero-copy-wasm-draw-list.md`
- Modify: `core/crates/vbie-wasm/src/lib.rs`, `runtimes/web/src/bridge/wasm.ts`, `runtimes/web/src/api/player.ts`, `runtimes/web/test/player.test.ts`, `runtimes/web/AGENTS.md`
- Delete: `runtimes/web/src/player/loop.ts`, `runtimes/web/test/loop.test.ts`

**Interfaces:**
- Rust (`vbie-wasm`, replacing `draw_list`):
  ```rust
  /// Encodes the frame into the instance's buffer; returns its length in bytes.
  pub fn draw(&mut self, width: f32, height: f32, fit: u32) -> usize;
  /// Address of that buffer in WASM linear memory (valid until the next call on this instance).
  pub fn draw_list_ptr(&self) -> usize; // self.out.as_bytes().as_ptr() as usize — safe Rust
  ```
- TS (`bridge/wasm.ts`):
  ```ts
  export function ensureWasm(input?: InitInput): Promise<void>; // keeps InitOutput.memory
  /** Zero-copy view of the frame; read it before any other call into WASM. */
  export function drawListView(inst: WasmInstance, width: number, height: number, fit: number): Uint8Array;
  // = const len = inst.draw(w, h, fit); new Uint8Array(memory.buffer, inst.draw_list_ptr(), len)
  ```
- TS (`player/ticker.ts`):
  ```ts
  /** One requestAnimationFrame loop for every subscriber; dt per subscriber starts at 0, clamped to [0, 0.1] s. */
  export class Ticker {
    constructor(raf?: (cb: (t: number) => void) => number, caf?: (h: number) => void); // late-bound defaults
    add(tick: (dtSeconds: number) => void): () => void; // returns remove(); first add starts rAF, last remove cancels it
  }
  export const sharedTicker: Ticker;
  ```
  Subscribers run over a snapshot, so add/remove inside a tick is safe; a subscriber added during a frame first runs on the next one.
- Player: `start` = `this.remove ??= sharedTicker.add((dt) => this.tick(dt))`; `stop` calls and clears it; `render` decodes `drawListView(...)`.
- ADR-0005 (Status Accepted): context (P0 copied a `Vec<u8>` per frame); decision (address + length, JS view, Call 10); rules (view valid until the next call into WASM, which may overwrite the buffer or grow memory and detach `memory.buffer`; `decode` copies everything, image bytes included, before returning); rejected (`js_sys::Uint8Array::view`, which needs `unsafe`; returning `Vec<u8>`); consequence (`vbie-wasm` keeps `forbid(unsafe_code)`; no exception to the workspace lint is needed).

- [ ] **Step 1: Write failing tests**
  - `ticker.test.ts` `one_raf_for_many_subscribers`: two `add`s → `raf` called once per frame; both get ticks; removing one keeps the loop; removing both → `caf` called once.
  - `ticker.test.ts` `dt_starts_at_zero_per_subscriber_and_clamps`: A added before frame 1000; B added after it; frames 1000, 1016, 3016 → A `[0, 0.016, 0.1]`, B `[0, 0.1]` (`toBeCloseTo` for 0.016).
  - `ticker.test.ts` `removing_during_a_tick_is_safe`: A removes B inside its tick → B still gets that frame (snapshot), not the next.
  - `wasm.test.ts` (`describe.skipIf(!existsSync('src/wasm/vbie_wasm_bg.wasm'))`) `view_matches_golden_and_decode_survives_next_draw`: `ensureWasm(readFileSync(...bg.wasm))`, load `fixtures/bounce.vbie.json`, `advance(0.5)`, `drawListView(inst, 200, 200, 0)` equals `fixtures/golden/bounce/t0500.bin`; `cmds = decode(view)`, `advance(0.25)`, another `drawListView`, `debugDump(cmds)` still equals `t0500.txt`.
  - `player.test.ts`: mocks move to `sharedTicker.add` and `drawListView`; the two existing tests keep their assertions; new `players_share_one_ticker`: three players → `add` called three times, no per-player loop object.
- [ ] **Step 2:** `cargo test -p vbie-wasm`; `scripts/build-wasm.sh && pnpm --filter @vbie/web test` → FAIL.
- [ ] **Step 3: Implement**; delete `loop.ts`/`loop.test.ts`; write ADR-0005; `runtimes/web/AGENTS.md`: `player/ticker.ts` is the shared rAF ticker, `drawListView` lifetime rule.
- [ ] **Step 4: Verify** `cargo clippy --all-targets -- -D warnings` (no `unsafe` added: `grep -n unsafe crates/vbie-wasm/src/lib.rs` → nothing); `scripts/build-wasm.sh`; `pnpm --filter @vbie/web test` (wasm test runs, not skipped), `tsc --noEmit`, `lint`; `pnpm --filter @vbie/react test` → PASS. Browser check: `pnpm --filter web-gallery dev`, open it in the browser pane with 50 players → animation runs, no console errors.
- [ ] **Step 5: Commit** `perf(web): share one rAF ticker and read the draw list in place` (+ Co-Authored-By line).

---

### Task 12: Flutter SPM support, ADR-0002 cleanup, CI

**Files:**
- Create: `runtimes/flutter/ios/vbie_flutter/Package.swift`, `runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/vbie_flutter.c` (moved from `ios/Classes/`), `runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/include/vbie_flutter.h` (empty public header so SPM accepts the C target)
- Modify: `runtimes/flutter/ios/vbie_flutter.podspec` (`source_files 'vbie_flutter/Sources/vbie_flutter/**/*.{c,h}'`, `vendored_frameworks 'vbie_flutter/Frameworks/VbieFFI.xcframework'`, the `-force_load` slice path likewise), `scripts/build-ios.sh` (output `runtimes/flutter/ios/vbie_flutter/Frameworks/VbieFFI.xcframework`), `runtimes/flutter/AGENTS.md`, `docs/adr/0002-p0-spike-results.md`, `.github/workflows/ci.yml`
- Delete: `runtimes/flutter/ios/Classes/`

**Interfaces:**
- `Package.swift` (swift-tools-version 5.9): `name: "vbie_flutter"`, `platforms: [.iOS("13.0")]`, `products: [.library(name: "vbie-flutter", targets: ["vbie_flutter"])]`, targets `.target(name: "vbie_flutter", dependencies: ["VbieFFI"])` and `.binaryTarget(name: "VbieFFI", path: "Frameworks/VbieFFI.xcframework")`.
- `vbie_flutter.c`: declares the eight exported functions (`vbie_file_load, vbie_file_free, vbie_instance_new, vbie_instance_free, vbie_advance, vbie_draw_list, vbie_invalidate_paths, vbie_error_message`) as `extern void name(void);` and keeps them with `__attribute__((used)) static void *const vbie_keep[] = { (void *)vbie_file_load, … };` plus a comment: referenced so the linker keeps them for `DynamicLibrary.process()` (Call 16).
- ADR-0002 "Problems found": suffix resolved items with "— resolved: …": debug rounding (P1a, ADR-0003/0004 debug text), `vbie_advance` comment (fixed in `vbie.h`), SPM warning (P1c), WASM copy and Dart per-frame objects (P1c, ADR-0005 and the Dart walker), one rAF loop per player (P1c shared ticker). "Recommendations": mark 1, 2, 3, 4, 6, 8 done with their phase; 5 → "done in code, needs device confirmation". Status stays Proposed (device rows still pending).
- CI: the web job comment becomes `# rust-toolchain.toml is at the repo root; rustup finds it from core/ too.`; the flutter job gains, after the gallery tests, `scripts/build-ios.sh` and `flutter build ios --simulator --debug` in `examples/flutter-gallery`.

- [ ] **Step 1: Write the failing check**: from repo root `scripts/build-ios.sh`, then in `examples/flutter-gallery`: `fvm flutter config --enable-swift-package-manager && fvm flutter build ios --simulator --debug` → before the change the output warns the plugin has no Swift Package Manager support (record the line).
- [ ] **Step 2: Implement** the files above.
- [ ] **Step 3: Verify**
  - Same build → succeeds with no SPM warning for `vbie_flutter`.
  - Launch the build on a booted iOS simulator (`fvm flutter run -d <simulator>`) → the gallery shows the animated box; the log has no `Failed to lookup symbol`.
  - `fvm flutter config --no-enable-swift-package-manager && fvm flutter build ios --simulator --debug` → succeeds (CocoaPods path); then restore the user's previous setting.
  - Plugin `fvm flutter test`, `fvm dart analyze --fatal-infos` → PASS.
- [ ] **Step 4: Commit** `build(flutter): Swift Package Manager support and P0 doc cleanup` (+ Co-Authored-By line).

---

### Task 13: Galleries list every fixture; final docs

**Files:**
- Create: `examples/web-gallery/src/fixtures.ts`, `examples/flutter-gallery/lib/fixtures.dart`, `examples/flutter-gallery/test/fixtures_test.dart`, symlink `examples/flutter-gallery/assets/fixtures` → `../../../fixtures`
- Modify: `examples/web-gallery/{src/App.tsx, package.json}` (drop `predev`/`prebuild`), `examples/flutter-gallery/{lib/main.dart, pubspec.yaml}` (assets `- assets/fixtures/`), `.gitignore` (drop `examples/web-gallery/public/`), `AGENTS.md` (status line: "P1c: runtime parity on Web and Flutter, reference renderer and image conformance"; web/flutter commands), `fixtures/README.md` (galleries read this directory)
- Delete: `examples/web-gallery/copy-fixture.mjs`, `examples/flutter-gallery/assets/bounce.vbie.json`

**Interfaces:**
- `src/fixtures.ts`: `/// <reference types="vite/client" />`; `export const FIXTURES: { name: string; url: string }[]` from `import.meta.glob('../../../fixtures/*.{vbie,vbie.json}', { query: '?url', import: 'default', eager: true })`, `name` = file name, sorted by name.
- `App.tsx`: a `<select>` of `FIXTURES` (default `bounce.vbie.json`) next to the 1/10/50 buttons; players use the selected `url`.
- `lib/fixtures.dart`: `Future<List<String>> fixtureAssets(AssetBundle bundle)` — `AssetManifest.loadFromAssetBundle(bundle)`, assets under `assets/fixtures/` ending `.vbie` or `.vbie.json`, sorted.
- `main.dart`: a `DropdownMenu<String>` filled from `fixtureAssets(rootBundle)` (default `assets/fixtures/bounce.vbie.json`) next to the count selector; views use `VbieSource.asset(selected)` and the grid is keyed by `(count, selected)`.

- [ ] **Step 1: Write the failing test**: `fixtures_test.dart` `lists every fixture`: `await fixtureAssets(rootBundle)` equals the sorted `assets/fixtures/<name>` for every file in `../../fixtures` ending `.vbie` or `.vbie.json` (11 entries).
- [ ] **Step 2:** `fvm flutter test` in `examples/flutter-gallery` → FAIL (`fixtures.dart` missing).
- [ ] **Step 3: Implement** both galleries.
- [ ] **Step 4: Verify**
  - `examples/flutter-gallery`: `fvm flutter test`, `fvm dart analyze --fatal-infos` → PASS.
  - `pnpm --filter web-gallery exec tsc --noEmit`, `lint`, `build` → PASS. `scripts/build-wasm.sh && pnpm --filter web-gallery dev`, open it in the browser pane: the select lists 11 fixtures; choosing each renders without console errors (images shows the PNG and the JPEG; paint shows the purple-middle gradient).
  - Flutter gallery on an iOS simulator: the dropdown lists 11 fixtures; images, clip and kitchen-sink render.
  - Full sweep: `cargo test --workspace`, clippy, fmt, coverage (Task 6 command); `pnpm --filter @vbie/web test`; `pnpm --filter @vbie/react test`; plugin `fvm flutter test` with `VBIE_FFI_LIB` → PASS.
- [ ] **Step 5: Commit** `feat(examples): galleries list every fixture` (+ Co-Authored-By line).
