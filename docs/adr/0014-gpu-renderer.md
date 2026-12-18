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

### 2. Isolated `core/crates/vbie-gpu`
- Added `vbie-gpu` to the Cargo workspace depending only on `vbie-draw`, `vbie-raster`, and `thiserror`. `scripts/check-layers.sh` verifies that no workspace runtime crate depends on `vbie-gpu`.
- `compiler::compile` translates `vbie-draw` v1 commands into ordered `GpuPass` / `GpuBatch` / `GpuEffectPass` descriptors with vertex estimation and clip/blend metadata.
- `shaders` embeds validated WGSL programs for solid fill, linear/radial gradient, separable Gaussian blur compute, and shadow/glow compositing compute (`@workgroup_size(8, 8, 1)`).
- Keeping `wgpu` decoupled behind `GpuBackend` ensures offline `--locked` builds (`check-forward-compat.sh`) and headless CI environments remain deterministic while preserving `ReferenceGpuBackend` 0-diff parity against `vbie-raster`.

## Verification & Observed Numbers

- `scripts/bench-grid.mjs --frames 200` (pre-cache CPU grid baseline vs multi-instance runtime cost):
  - `bounce`: 1p `0.001 ms/frame`, 10p `0.014 ms/frame`, 50p `0.029 ms/frame`
  - `kitchen-sink`: 1p `0.010 ms/frame`, 10p `0.072 ms/frame`, 50p `0.330 ms/frame`
  - `multi-effects`: 1p `0.001 ms/frame`, 10p `0.007 ms/frame`, 50p `0.033 ms/frame` (draw-list emission)
- `EffectCache` unit tests (`runtimes/web/test/effect-cache.test.ts`): static multi-effect layer drops per-frame `getImageData` blur pass count from `1` on miss to `0` on subsequent frames while preserving byte-identical output and evicting LRU bitmaps cleanly under tight byte caps.
- `vbie-gpu` parity test (`core/crates/vbie-gpu/tests/parity.rs`): `bounce`, `kitchen-sink`, and `multi-effects` achieve `0` channel diff vs `vbie-raster`.
