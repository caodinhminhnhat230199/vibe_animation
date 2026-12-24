# ADR-0014: Static-Layer Effect Cache & Isolated `vbie-gpu` Architecture

- **Status:** Accepted
- **Date:** 2026-12-18
- **Scope:** `@vbie/web` (`EffectCache` in `runtimes/web/src/render/effect_cache.ts`), `core/crates/vbie-gpu`

## Context

1. Repeated multi-effect stacks (`Blur`, `Glow`, `DropShadow`, `InnerShadow`) on static UI layers re-run CPU premultiplied 3-box blurs every frame unless the filtered offscreen bitmap is cached across frames.
2. Longer-term hardware acceleration needs an isolated GPU draw-list compiler and WGSL pipeline crate (`vbie-gpu`) that shares `vbie-draw` wire semantics without leaking GPU/window dependencies into `vbie-runtime`, `vbie-ffi`, `vbie-wasm`, or `vbie-editor-core`.

## Decisions

### 1. `@vbie/web` Bounded LRU Effect Bitmap Cache
- Added `EffectCache` with a strict `64 MiB` byte budget (`4 * width * height` per cached offscreen context). Dropped canvases explicitly reset `width = height = 0` so browser backing stores release immediately.
- Cache keys capture canvas pixel dimensions, current Canvas2D transform matrix, `gpuEffects` flag, the effect header (`effectBegin` / `effectStackBegin`), canonical inner commands up to matching `layerEnd`, and monotonic `pathVersions` / `imageVersions`.
- `Replayer` tracks raw path bytes so identical repeated `definePath` commands keep their `pathVersion` rather than busting the cache, while genuine `updatePath` / `freePath` / decoded `defineImage` transitions bump versions and invalidate stale bitmaps.
- Layers with `BackgroundBlur` (`kind === 5`), undecoded images, or inline path/image mutations bypass caching so backdrop reads always reflect dynamic layers underneath.

#### Effect stacks on moving layers (2026-12-25)

The cache helps only a layer that stands still. On a moving one, each stack ran its CPU blur over the whole canvas on every
frame: a character with seven inner shadows played at 2.5 fps in the editor (2064 x 1652 pixels, Apple M2 Pro).

- With `gpuEffects`, a stack is drawn with `ctx.filter` and compositing and reads no pixel back, as the Flutter runtime
  does. The same file plays at 60 fps, the limit of the test display. A blur differs from the reference by up to 4%. An
  inner shadow on a see-through layer is a little weaker than in the reference; on an opaque one it matches.
- A stack with `spread` still runs on the CPU, because `ctx.filter` cannot widen a shape. So does every stack in a
  browser without `ctx.filter`. That path now covers only the area the effects reach, with the same bytes as before:
  12.5 fps for the same file.

### 2. Isolated `core/crates/vbie-gpu`
- Added `vbie-gpu` to the Cargo workspace depending only on `vbie-draw`, `vbie-raster`, and `thiserror`. `scripts/check-layers.sh` verifies that no workspace runtime crate depends on `vbie-gpu`.
- `compiler::compile` translates `vbie-draw` v1 commands into ordered `GpuPass` / `GpuBatch` / `GpuEffectPass` descriptors with vertex estimation and clip/blend metadata.
- `shaders` embeds validated WGSL programs for solid fill, linear/radial gradient, separable Gaussian blur compute, and shadow/glow compositing compute (`@workgroup_size(8, 8, 1)`).
- The default workspace gate uses `ReferenceGpuBackend`. The opt-in `hardware` feature enables the desktop renderer behind the same `GpuBackend` interface. Runtime crates have no new dependencies.

## Verification & Observed Numbers

- `scripts/bench-grid.mjs --frames 200` (pre-cache CPU grid baseline vs multi-instance runtime cost):
  - `bounce`: 1p `0.001 ms/frame`, 10p `0.014 ms/frame`, 50p `0.029 ms/frame`
  - `kitchen-sink`: 1p `0.010 ms/frame`, 10p `0.072 ms/frame`, 50p `0.330 ms/frame`
  - `multi-effects`: 1p `0.001 ms/frame`, 10p `0.007 ms/frame`, 50p `0.033 ms/frame` (draw-list emission)
- `EffectCache` unit tests (`runtimes/web/test/effect-cache.test.ts`): static multi-effect layer drops per-frame `getImageData` blur pass count from `1` on miss to `0` on subsequent frames while preserving byte-identical output and evicting LRU bitmaps cleanly under tight byte caps.
- `vbie-gpu` parity test (`core/crates/vbie-gpu/tests/parity.rs`): `bounce`, `kitchen-sink`, and `multi-effects` achieve `0` channel diff vs `vbie-raster`.

### Hardware prototype

`WgpuBackend` replays solid fills with path definitions, updates and frees, affine transforms, and saved state. Lyon tessellates cubic paths and both fill rules into ordered triangles. A wgpu shader premultiplies color and the render pass blends and resolves 4× multisample coverage before reading pixels back. It returns an explicit unsupported error for clips, gradients, strokes, images, meshes, masks, layers and effects. Callers can choose the reference backend for those draw lists. The prototype accepts surfaces through 2048 × 2048, 4 MiB of draw-list input, 256 points per filled path, 65,536 filled points and 262,144 vertices per frame, and coordinates within ±16,384 after transform. A worst-case self-intersecting 256-point path renders at 2048 × 2048 in about 90 ms (release); at 1,024 points tessellation alone took 0.39 s. wgpu errors are captured with error scopes and returned as `GpuError::Wgpu` instead of panicking.

```sh
cd core
VBIE_REQUIRE_GPU=1 cargo test --locked -p vbie-gpu --features hardware --test hardware -- --nocapture
VBIE_REQUIRE_GPU=1 cargo test --locked --release -p vbie-gpu --features hardware --test hardware hardware_replay_timings -- --ignored --nocapture
```

The hardware test on Apple M2 Pro (Metal) requires every channel within 96 of `vbie-raster` and no more pixels differing by over 12 than the reference has edge pixels. 4× MSAA quantizes coverage in quarter steps, and all four samples can miss a sliver at a sharp tip. Observed maximum channel differences: `bounce` at t=0.5 0 (axis-aligned), `bounce` at t=0.3 48, `button` 64, two overlapping semi-transparent triangles 32, an even-odd star under a translucent star 80, and an unbalanced `Restore` 0. A control test shows a half-pixel shift of the reference exceeds the bound. The test also checks the exact rejection reason for effects, sizes, byte, point and coordinate budgets and malformed contours. `scripts/check-all.sh` lints the `hardware` feature and runs these tests, which skip when no adapter exists. The optional Metal dependency `block 0.1.6` produces a Cargo future-compatibility warning on the pinned compiler.

On the same adapter, with 100 samples after 10 warm-up frames at t=0.5, the following CPU and GPU times included complete frame replay and readback of GPU results. Both backends received the same previously compiled pass plan. This comparison covers the hardware subset and shows the cost of submitting and reading back small frames.

| Fixture | Reference median / p90 | wgpu median / p90 |
|---|---:|---:|
| bounce | 0.009 / 0.009 ms | 1.775 / 2.602 ms |
| button | 0.040 / 0.041 ms | 1.690 / 1.963 ms |
