# ADR-0011: Layer Effects (Blur and Glow, Format 1.5)

- Status: Accepted
- Date: 2026-12-17
- Scope: `spec/registry.json` (`1.5`), draw list `EFFECT_BEGIN` (`0x13`), Rust/Web/Flutter renderers, Editor inspector

## Context

Designs such as glowing UI buttons and soft shadows previously had to approximate blur or neon glow using stacked semi-transparent strokes. Real offscreen blur and glow need to render identically across the reference Rust rasterizer, Web (`Canvas2D`), and Flutter (`dart:ui`), while keeping older format readers working safely.

## Decision

1. **Format `1.5` registry keys (`effects` group `900..999`):**
   - Bump `spec/registry.json` format version to `1.5` and move `[900, 999]` from `reserved` into `groups` as `effects` (`since: "1.5"`).
   - Add enum `EffectMode` (`none = 0`, `blur = 1`, `glow = 2`, all `since: "1.5"`).
   - Add animatable properties `effectMode` (default `"none"`), `effectRadius` (`float`, default `4`, UI/runtime clamped `0..32`), and `effectColor` (`color`, default `"#FF00DFFF"`) on `Group`, `Bone`, `Shape`, `Image`, and `Text` (`since: "1.5"`).
   - Documents using format `1.5` declare `minRuntime: 1.5`, so older `1.0` runtimes reject them cleanly.
2. **Draw list opcode `EFFECT_BEGIN` (`0x13`):**
   - Payload: `opacity: f32`, `blend: u8`, `effect: u8` (`1 = blur`, `2 = glow`), `sigma: f32`, `tint: u32` (`#AARRGGBB`), terminated by `LAYER_END` (`0x0d`).
   - Unlike a single-draw `LAYER_BEGIN`, `EFFECT_BEGIN` never collapses away its offscreen isolation.
3. **Cross-runtime filter & clip parity:**
   - Offscreen buffers cap surface size at `4 MP` (`4 * 1024 * 1024` pixels) and `sigma` at `32.0` (`sigma <= 0` or non-finite skips the effect layer cleanly).
   - Rust (`vbie-raster`) and Web (`runtimes/web/src/render/effects.ts`) run a 3-pass separable box-blur approximation in premultiplied RGBA with transparent out-of-bounds samples over active tight bounds (matching `vbie-raster` and Flutter's `ui.ImageFilter.blur(..., tileMode: TileMode.decal)` pixel-for-pixel in conformance checks), while `browserHost` enables GPU-accelerated `Canvas2D` `ctx.filter = blur(...)` (`applyEffectGpu`) for locked 60fps browser playback without CPU pixel readback. Glow blurs alpha tinted by `effectColor` and composites the original source over the glow before applying the outer `opacity` and `blend`.
   - When an ancestor clip is active, `EFFECT_BEGIN` captures the unfiltered child pixels outside the inherited clip so blurred/glowing fringes spill cleanly through the ancestor clip at composite time.
4. **Editor UI & Agent authoring:**
   - `editor/src/panels/LayerEffect.tsx` exposes `Layer effect`, `Effect radius`, and `effectColor` inside `DesignPanel` (with keyframe `◆` toggles for `effectRadius` and `effectColor`), and `DEEPSEEK_INSTRUCTIONS` documents `effectMode`, `effectRadius`, and `effectColor`.

## Consequences

- `fixtures/layer-effects.vbie.json` and its golden draw lists and PNGs enforce byte-identical draw-list and visual conformance across Rust, Web, and Flutter.
- Pre-`1.5` runtimes reject format `1.5` binaries cleanly (`scripts/check-forward-compat.sh`).
