# vbie P1 — Format v1 + runtime: design

Status: approved for execution (the user asked to proceed without further questions; every "Call:" below is the author's decision, open to change).
Parent spec: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` (roadmap P1, sections 3, 6, 12, 13, 16).
Base: branch `feat/p1-format-v1`, forked from `feat/p0-spike` (57e5e57). Local commits only — no remote, no push.

## Intent

P1 turns the P0 spike into a real foundation: a frozen, versioned file format; the full P1 feature set from the spec's feature table rendered identically on Web, React and Flutter; and the tooling that proves it (CLI + image conformance). Done when: a hand-written JSON file converts to binary and renders the same on all three runtimes, with draw-list goldens and image goldens green.

## Goals

- Format v1 that later phases extend without breaking structure (key ranges reserved for P3–P5).
- Every P1 row of the spec's feature table works end to end.
- Cross-platform equality is proven by tests, not by eye.
- Pay down the P0 debt recorded in ADR-0002.

## Non-goals (P1)

- Editor (P2), state machine / listeners / events (P3), text, bones, mesh, IK (P4), layout, data binding, blur/shadow effects, iOS/Android native runtimes, React Native, GPU renderer (P5).
- Alpha masks (Call: clip paths only in P1; masks move to P2 — they need offscreen layers on every platform).
- Remote, push, publishing packages.

## Anti-goals

- A platform computing geometry itself (trim, dash, shape outlines must come from the core).
- A format change that breaks P0/P1 files in later phases.
- Golden files edited by hand.

## Approaches considered

1. One P1 plan — rejected: ~3–4× P0, tasks too large to review.
2. **Three sequential parts, each with its own plan (chosen)** — P1a Format v1 → P1b Shapes & animation → P1c Runtime parity & image conformance. Each builds on the previous one.
3. Feature-sliced vertical slices (one feature through all layers at a time) — rejected: re-touches the format and every runtime per slice; the registry must exist first anyway.

## P1a — Format v1

- **Registry (single source of truth):** `spec/registry.json` lists every type (`typeKey` u16, name, parent types) and property (`propertyKey` u16, name, owner types, value kind `uint | float | color | string | bytes | bool | id | enum`, default). Keys are never renumbered.
  - Call: key ranges — core 1–99, shapes 100–199, paint 200–299, animation 300–399, interaction 400–499 (P3), text 500–599 (P4), rig 600–699 (P4), layout 700–799, data 800–899, effects 900–999 (P5). P1 registers concrete keys for P1 features only; later ranges are reserved by name in the registry (`"reserved": [{"range": [400,499], "for": "interaction"}]`).
- **Codegen:** `tools/codegen` (Rust bin crate in the core workspace) generates `core/crates/vbie-schema` (Rust consts + defaults), `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`. CI regenerates and fails on diff.
- **Binary `.vbie`:** exactly the parent spec §3: header `magic "VBIE" | major u16 | minor u16 | minRuntime u16.u16 | flags u32`, then `objectCount varuint`, each object `typeKey varuint | propertyCount varuint | (propertyKey varuint | byteLength varuint | value)*`. Values little-endian: uint/id/enum = varuint, float = f32, color = u32 ARGB, bool = u8, string = UTF-8, bytes = raw. `id` is a property (key 1), `parentId` key 2.
  - Unknown propertyKey → skipped by length. Unknown typeKey → object skipped (and its children treated as orphans and dropped). Both are counted and reported by `validate`.
- **JSON v1:** same flat object list as P0 with `"version": {"major": 1, "minor": 0}`, property names from the registry. Call: unknown JSON fields are ignored at load (forward compatibility) and reported as warnings by `vbie validate`; P0 files (`0.1`) are migrated on load.
- **Limits:** 16 MiB input, 100 000 objects; JSON object count enforced while streaming (no full `Vec<Value>` first); binary counts checked before allocation.
- **Numbers:** every float must be finite as f32 (P0 fix kept).
- **Loading:** `File::from_bytes(&[u8])` auto-detects binary (magic `VBIE`) vs JSON (`{`). FFI `vbie_file_load` and WASM `WasmFile::load` use it; old `from_json` stays as a thin wrapper.
- **CLI `vbie`** (crate `core/crates/vbie-cli`): `validate <file>`, `convert <in> <out>` (by extension, lossless JSON ⇄ binary round trip), `dump <file> --time <s> [--size WxH]` (debug draw list text). `render-png` arrives in P1c.
- **Debug text rounding (contract fix):** `n = round_half_away_from_zero(f64(v) × 1000)`; print `n / 1000` with exactly 3 decimals; `n == 0` prints `0.000`. f32→f64×1000 is exact, so Rust, TS and Dart agree. All three implementations updated; goldens regenerate only if a value changes (they should not).

## P1b — Shapes, paint, composition, animation (core)

- **Nodes:** `Node`/`Group` (transform + `opacity`), `Shape`; transform gains `originX/originY`. Call: node opacity < 1 on a node with more than one drawable descendant uses `LAYER_BEGIN/END`; with a single drawable the opacity is folded into the paint alpha.
- **Geometry:** `Rect` (+ `cornerRadius`), `Ellipse`, `Polygon` (`points`, `cornerRadius`), `Star` (`points`, `innerRadius`), `PointsPath` (`closed`) with `Vertex` children (`x, y, inX, inY, outX, outY`, kind straight/cubic). All geometry properties are animatable; changed geometry emits `UPDATE_PATH`.
- **Paint:** `Fill` (`fillRule`), `Stroke` (`thickness`, `cap`, `join`, `miterLimit`), `SolidColor`, `LinearGradient` (`startX/Y, endX/Y`), `RadialGradient` (`centerX/Y, radius`), `GradientStop` (`color`, `position`). Call: gradient coordinates are in the shape's local space.
- **Path effects (computed in the core):** `TrimPath` (`start`, `end`, `offset`, mode `sequential | synchronized`) and `Dash` (`dashes` list, `offset`). The core measures and cuts paths (cubic flattening with a fixed tolerance) and emits the result as path geometry — platforms never trim.
- **Composition:** `ClipPath` (`sourceId` = a Shape whose geometry clips its parent's subtree, `fillRule`); `blendMode` on Shape (normal, multiply, screen, overlay, darken, lighten, color-dodge, color-burn, hard-light, soft-light, difference, exclusion; Call: the 12 separable modes only).
- **Images:** `ImageAsset` (`bytes`, `mime` png/jpeg) + `Image` node (`assetId`, `width`, `height`). Core emits `DEFINE_IMAGE` once (like DEFINE_PATH) and `IMAGE` per frame; platforms decode.
- **Animation:** keyframes on any float or color property, and on Vertex positions (path morph). Interpolators: `Hold`, `Linear`, `Cubic`, `Elastic` (`amplitude`, `period`, `easing in|out|inOut`), `Spring` (`mass`, `stiffness`, `damping`; Call: closed-form damped spring normalized to the segment duration). Colors interpolate per channel in straight (non-premultiplied) sRGB. `Animation.speed`.
- **Draw list v1 (opcodes, exact layouts pinned in the P1b plan):** existing `0x01–0x05` unchanged; new `UPDATE_PATH 0x06`, `FREE_PATH 0x07`, `CLIP_PATH 0x08`, `FILL_LINEAR 0x09`, `FILL_RADIAL 0x0A`, `STROKE 0x0B`, `LAYER_BEGIN 0x0C`, `LAYER_END 0x0D`, `DEFINE_IMAGE 0x0E`, `IMAGE 0x0F`. `VERTICES` stays reserved for P4.
- **Draw-list goldens:** a fixture set in `fixtures/` (one file per feature group plus one "kitchen sink"), each with draw-list goldens at fixed times, plus an encoder-built contract golden that contains every opcode, verb, fill rule, cap/join and a non-opaque color.

## P1c — Runtime parity, image conformance, P0 debt

- **Replay:** `@vbie/web` (Canvas2D) and `vbie_flutter` (dart:ui) implement every P1 opcode. Decoders reject what Rust rejects (unknown fill rule / verb / opcode).
- **Reference renderer:** crate `vbie-raster` (tiny-skia) replays a draw list to RGBA; `vbie render-png <file> --time <s> --size WxH --out <png>`. Image goldens in `fixtures/golden-img/<fixture>/t####.png` are produced by the reference renderer only.
- **Image conformance:** TS renders with `@napi-rs/canvas` in Vitest; Dart renders with `PictureRecorder` → `toImage` in `flutter test`; both compare to the reference PNG with the parent spec's tolerance (≤ 8/255 per channel, ≤ 0.5 % of pixels beyond it). Call: a fixture may carry a documented per-fixture tolerance override only for anti-aliasing-heavy cases, recorded in `fixtures/README.md`.
- **P0 debt:** one shared `requestAnimationFrame` ticker for all web players; zero-copy WASM draw list (view into WASM memory, with an ADR permitting the narrowly scoped `unsafe`); Dart replay reads `ByteData` directly without per-frame `Command` objects; Swift Package Manager support for `vbie_flutter`; fix stale ADR-0002 lines and the CI comment about `rust-toolchain.toml`.
- **Examples:** galleries list every fixture (dropdown), not just bounce.

## Constraints (carry over from P0)

Rust stable pinned in `rust-toolchain.toml` (repo root); Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM; workspace lints (`unsafe` only in `vbie-ffi`, plus the one ADR-approved exception in P1c); no `unwrap`/`expect` outside tests; core line coverage ≥ 90 %; layer rules (draw/format independent, runtime above, adapters thin); ≤ ~400 changed lines per task excluding generated files and goldens; conventional commits, local only.

## Left to the builder

Exact Rust type names inside crates, file splits within the stated crates, test names beyond the ones each plan pins, cubic flattening tolerance value (documented), fixture contents beyond the coverage listed above.
