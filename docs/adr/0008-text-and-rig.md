# ADR-0008: Text and Rig (P4a — Text)

- Status: Accepted (P4a)
- Date: 2026-12-15
- Scope: Phase 4 Part A (Text engine, format `1.2`, 3-runtime `setText`/`getText`, and editor Text tool & `TextSection`). P4b (Bones & Skin) and P4c (Constraints & IK) will extend this ADR.

## P4a — Text

### Context

Every `.vbie` runtime renders frames by replaying a platform-neutral binary draw list (`vbie_draw`) emitted by the Rust core (`vbie-runtime`). Relying on OS text APIs (Canvas2D `fillText`, Flutter `ParagraphBuilder`, CoreText) would break pixel determinism across Linux/macOS/Web/iOS/Android because line breaking, kerning, diacritic positioning, and font fallback differ per OS.

We also needed embedded fonts (so exported files stay self-contained), multi-run styled rich text inside one `Text` box, animated text layout/run properties, runtime text replacement (`setText` / `getText`), and safe failure when an older runtime (`1.0`/`1.1`) opens a file containing Text.

### Decisions

1. **Format `1.2`, non-skippable `text` group (`[500, 599]`)**:
   - Added non-skippable `text` group (`since: "1.2"`, `skippable: false`) in `spec/registry.json` (`FORMAT_MINOR = 2`, codegen regenerated Rust/TS/Dart schemas). Using any `FontAsset` (`500`), `Text` (`501`), or `TextRun` (`502`) raises `minRuntime` to `"1.2"`; older CLIs/runtimes (`1.0`/`1.1`) reject those files cleanly with `UnsupportedVersion` instead of silently dropping text.
   - Enums: `TextAlign` (`left`, `center`, `right`), `TextWrap` (`noWrap`, `wrap`), `TextOverflow` (`visible`, `clip`).
   - Properties `500–507`: `align`, `wrap`, `overflow`, `lineHeight`, `letterSpacing` on `Text`; `text`, `fontId`, `fontSize` on `TextRun`. Shared props (`name`, `x`, `y`, `rotation`, `scaleX`, `scaleY`, `opacity`, `originX`, `originY`, `blendMode`) and animatable `objectId` targets include `Text` / `TextRun`, and `Listener`/`StateTransition` `targetId` accepts `Text`.

2. **Pure-safe-Rust shaping & outline pipeline (`vbie-runtime/src/text/`)**:
   - Pinned `rustybuzz = "=0.20.1"` and `ttf-parser = "=0.25.1"` (no `unsafe`, no C HarfBuzz FFI) under `#![forbid(unsafe_code)]`.
   - `Text` transforms glyph outlines from font Y-up units into artboard Y-down space using `fontSize / upem` scale and `baseline = ascent * scale`, keeping exact cross-platform glyph outlines emitted via standard draw-list `DefinePath` / `UpdatePath` / `DrawPath` / `FreePath` opcodes (no new draw-list opcode needed).
   - Shaping & outline safety budgets (`vbie-runtime/src/text/mod.rs`): `MAX_FONTS = 32`, `MAX_FONT_BYTES = 4 MiB`, `MAX_TEXT_RUNS = 1024`, `MAX_TEXT_BYTES = 16 KiB`, `MAX_GLYPHS_PER_TEXT = 4096`, and `MAX_OUTLINE_VERBS = 65_536` protect against hostile `.ttf`/`.otf` fonts and runaway text payloads without panics.
   - Combining marks keep the same cluster as their base glyph when applying `letterSpacing` so Vietnamese and multi-mark diacritics stay anchored over their base characters.

3. **Scene caching, clipping, hit-testing, and animation (`vbie-runtime`)**:
   - `TextCache` builds run paths once per static `Text` node (`DefinePath`) and only re-shapes/emits `UpdatePath` on frames where animated layout/run properties or runtime `set_text` overrides mark the node dirty (`needs_layout` / `dynamic`).
   - `Text` with `overflow: "clip"` emits `ClipPath` (resolved to `[bw, bh]`) with an empty-clip guard (`width <= 0 || height <= 0`) so zero-area boxes never trap clipped content.
   - Hit testing (`vbie_runtime::hit`) includes `Text` bounding boxes so state-machine `Listener` targets work identically on `Text`, `Shape`, `Group`, and `Image`.

4. **Cross-platform runtime APIs (`set_text` / `get_text`)**:
   - Rust `Instance::{set_text, get_text, text_runs}` tracks runtime overrides keyed by `run_name` (updating every `TextRun` with matching `name` and returning the first match) and restores base text cleanly on `reset()`.
   - Exposed uniformly across C ABI (`vbie-ffi`: `vbie_set_text`, `vbie_get_text` wrapped in `catch_unwind`, regenerated `include/vbie.h`, keep-alive table in `vbie_flutter.c` at 19 exported symbols), WASM (`vbie-wasm`), Web (`@vbie/web`), React (`@vbie/react` pre-load queue + `useVbie` + `VbieHandle`), and Flutter (`vbie_flutter` `NativeInstance` + `VbieController` pre-load queue + paused-view repaint trigger).

5. **Editor integration (`vbie-editor-core` + `@vbie/editor`)**:
   - Added `Command::AddFont`, `Command::AddText`, `Query::Fonts`, `Query::Text`, root `FontAsset` summary counts (`summary.rs`), `size::expand` resizing (`width`/`height` with auto-sized AABB fallback when `<= 0`), `transform`/`ungroup`/`delete`/keyframe support, and `@vbie/editor` bindings.
   - Bundled Apache-2.0 `Roboto-Regular.ttf` (`171,676` bytes) in `editor/src/assets/`, added `TextTool` (`T`, auto-sized click or fixed-box drag, single embedded Roboto asset reused across nodes), and `TextSection` inside `DesignPanel` (layout controls, run text live preview, `.ttf`/`.otf` font import with a `16 MB` pre-read guard in UI and `MAX_FONT_BYTES = 4 MiB` enforced in `vbie-editor-core` / `vbie-runtime` with atomic rollback, `+ Run`/`- Run`, and Animate ◆ keyframe toggles).

### Measurements & Conformance

- **Binary size impact** (measured in release mode on macOS arm64 / `wasm32-unknown-unknown` vs P3c baseline):
  - `vbie_wasm_bg.wasm`: `1,278,829 B` raw / `429,060 B` (`gzip -9`) — well within spec §20 target after `rustybuzz` + `ttf-parser`.
  - `libvbie_ffi.dylib`: `1,769,168 B` raw.
- **Canonical fixture & goldens**: `fixtures/text.vbie.json` (`29` objects, format `1.2`, multi-run Vietnamese + ASCII wrapping, alignment, overflow clip, animated `fontSize` / `color` / `letterSpacing`) contributes `16` draw-list golden files (`8 .bin` + `8 .txt` across `t{0000,0250,0500,1000}` and `s{0000,0250,0500,1000}`) and `4` reference PNGs (`t0000`..`t1000`), bringing the full 14-fixture conformance suite to `112` `.bin` draw lists (`224` `.bin`/`.txt` files) and `56` reference PNGs (`vbie-raster`).
- **3-runtime conformance**: Web (`@napi-rs/canvas`) and Flutter (`dart:ui`) match `vbie-raster` image goldens under a `fixtures/golden-img/overrides.json` threshold of `36‰` (`maxBeyondPermille: 36` on `text`, observed worst Web `t0000`: `31.68‰` from dense small-text subpixel anti-aliasing differences across rasterizers). Pre-P3 `1.0` CLI forward-compatibility check confirms `fixtures/text.vbie.json` is rejected (`UnsupportedVersion`).
