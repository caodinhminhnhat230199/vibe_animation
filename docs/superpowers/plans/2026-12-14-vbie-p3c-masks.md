# vbie P3c — Masks and P3 close-out: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
>
> **Executor note.** Read **Global Constraints**, **Calls**, and **Contracts** together with your task brief; everything needed for parity across Rust, TypeScript, and Dart is specified verbatim there.

**Goal:** Support alpha and luminance masks (with optional `invert`) end to end: `Shape.maskMode` / `Shape.invert` in format v1.1 (non-skippable so older `1.0` runtimes reject masked files with `UnsupportedVersion`), draw list v1.1 opcodes (`0x10..0x12`), identical replay in `vbie-raster`, Web Canvas2D (`@vbie/web`), and Flutter `dart:ui` (`vbie_flutter`), editor controls (`Use as mask` context menu, layer mask icon, Design panel Mask + Invert), conformance goldens, ADR-0007 `## P3c — Masks`, and the P3 results page.

**Architecture:** `spec/registry.json` adds `MaskMode` (`none`, `alpha`, `luminance`) and `Shape` properties `maskMode` (`115`) and `invert` (`116`) with `since: "1.1"` in the non-skippable `shapes` range. `vbie-draw` appends opcodes `0x10 MASK_BEGIN`, `0x11 MASK_CONTENT`, `0x12 MASK_END`. `vbie-runtime` groups sibling nodes inside any parent under each preceding mask `Shape` (`maskMode != none`), emitting the mask subtree at `factor = 1.0` / `BlendMode::Normal` and the masked sibling slice with inherited opacity. `vbie-raster`, `@vbie/web`, and `vbie_flutter` replay masks identically (offscreen alpha/luminance masking with shared depth budget and malformed-stream safety), and `@vbie/editor` surfaces masking in `LayersPanel` and `DesignPanel`.

**Tech Stack:** Rust (edition 2024, workspace as pinned), TypeScript 5.9, `@napi-rs/canvas`, React `19.3.1`, Vite `7.3.8`, Vitest `3.2.7`, Dart/Flutter `3.47.2` via FVM. **No new dependency** (Rust, npm, or pub).

**Spec:** `docs/superpowers/specs/2026-12-12-vbie-p3-design.md`, sections "Masks", "Draw list and runtimes", and "Split (P3c)". Builds on ADR-0003 (format v1), ADR-0004 (draw list v1), ADR-0006 (editor), and ADR-0007 (state machine).

---

## Global Constraints

- Work on branch `feat/p3-interaction`. **Local commits only** — never push to `origin`, never switch branches, never commit `.sdd/` or `.superpowers/`. Stage each task's files explicitly.
- Prefix Rust/Node/pnpm commands with:
  `export PATH="/Users/nhat.cao/.nvm/versions/node/v24.11.0/bin:/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"`
- Pinned toolchains (`RULES.md` / `AGENTS.md`), zero new dependencies (`git diff core/Cargo.lock pnpm-lock.yaml runtimes/flutter/pubspec.lock` empty).
- Workspace lints: `unsafe_code = "forbid"` (except `vbie-ffi`); `clippy --all-targets -- -D warnings` (`unwrap_used`/`expect_used` denied outside tests); `cargo fmt --check`; `thiserror` error enums; no panic path reachable from untrusted format bytes, JSON, command inputs, or draw lists.
- Line coverage ≥ 90% in aggregate (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`, `vbie-raster`, `vbie-editor-core`) and individually for `vbie-editor-core` and `vbie-runtime`.
- Layer rules (`AGENTS.md`): `vbie-draw` and `vbie-format` remain independent; no runtime crate depends on `vbie-editor-core`; `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm`, and `vbie-cli`.
- Run `scripts/build-wasm.sh` after any change to `vbie-schema`, `vbie-draw`, `vbie-format`, or `vbie-runtime`/`vbie-wasm`, and `scripts/build-editor-wasm.sh` after any change to `vbie-editor-core`/`vbie-editor-wasm`, before Web/React/Editor checks. Rebuild `cargo build -p vbie-ffi` before Flutter tests.
- Run `scripts/check-all.sh` before marking every task done; never lower tolerances, weaken tests, or hand-edit generated files or goldens.
- Existing fixture goldens (`bounce`, `groups`, `shapes`, `paint`, `clip`, `images`, `effects`, `animation`, `kitchen-sink`, `kitchen-sink-B`, `loading-success`, `button`, `scenarios/button`) stay byte-identical. Only:
  - Task 2 purposefully updates `fixtures/golden/contract/drawlist.{bin,txt}` via `VBIE_UPDATE_GOLDEN=1` (`VBIE_GOLDEN_OK=1` at commit) with ADR-0004 updated in the same task;
  - Task 7 creates `fixtures/masks.vbie.json` and generates `fixtures/golden/masks/*` and `fixtures/golden-img/masks/*` via their golden tools (`VBIE_GOLDEN_OK=1`).
- Keep changes to ≤ ~400 changed lines per task (excluding generated code, goldens, and lockfiles) and files ≤ ~400 lines.
- Editor rules (`editor/AGENTS.md`) hold for Task 8 (`edit()`, `Select` blurs, single undo steps, Preview `inert`, every menu exit path closes cleanly).
- After completing and reviewing each task (via `scripts/sdd/mkdiff.sh` + `docs/process/reviewer.md`), update `.sdd/2026-12-14-vbie-p3c-masks/progress.md` and `docs/progress/2026-12-12-p3-progress.html` (and in Task 9 publish `docs/progress/2026-12-14-p3-results.html`).

---

## Calls (decisions this plan makes)

1. **Registry keys and non-skippable `minRuntime` (ADR-0003):** Add enum `MaskMode` (`none = 0`, `alpha = 1`, `luminance = 2`, all `since: "1.1"`) and properties `115` `maskMode` (`enum: MaskMode`, `owners: ["Shape"]`, `default: "none"`, `since: "1.1"`) and `116` `invert` (`bool`, `owners: ["Shape"]`, `default: false`, `since: "1.1"`) in the `shapes` range (`100–199`), keeping `format: { major: 1, minor: 1 }`. *Why:* keys `100..114` are used, leaving `115..199` free in `shapes` (matching P3 spec "Left to the builder"). Putting them in non-skippable `shapes` ensures files containing `maskMode` or `invert` automatically write `version: 1.1, minRuntime: 1.1` so pre-P3 `1.0` runtimes refuse them (`UnsupportedVersion`) instead of silently drawing masks as normal shapes; P1/P2/P3a files keep `minRuntime: 1.0`. Enum and bool properties remain non-animatable (ADR-0004 Call 19).
2. **Draw list v1.1 opcodes (`0x10..0x12`):** Append `0x10 MASK_BEGIN (mode u8)`, `0x11 MASK_CONTENT` (no payload), `0x12 MASK_END` (no payload) where `mode u8` encodes `0 = alpha`, `1 = luminance`, `2 = alpha-inverted`, `3 = luminance-inverted` (`>= 4` → `DecodeError::UnknownValue { offset, field: "mask", value }`). Debug text lines: `MASK_BEGIN alpha|luminance|alpha-inverted|luminance-inverted`, `MASK_CONTENT`, `MASK_END`. *Why:* encoding both kind and inversion into one enum byte keeps wire framing uniform with `LAYER_BEGIN`, preserves all existing `0x01..0x0F` bytes, and makes older P1/P2/P3a decoders fail cleanly on unknown opcode `0x10`.
3. **Sibling mask scope (Figma rule):** Within any node list (`Artboard` roots or a `Group`'s children, in file order), a `Shape` with `maskMode != none` is NOT drawn visibly into the parent; instead it masks the contiguous slice of following sibling nodes `[m + 1 .. end)` up to the next sibling `Shape` whose `maskMode != none` (or end of list). Setting `maskMode` on `Group`/`Image` is refused by schema ownership; a `ClipPath` whose `sourceId` points to a masked `Shape` still works independently on its own target because paths remain generated in depth-first pre-order. *Why:* matches Figma and the editor's top-first `LayersPanel` (where the mask sits directly beneath the layers it masks), supports multiple independent masks in one container without extra wrapper Groups, allows intersecting masks by nesting a masked Group inside an outer mask, and keeps sibling masks flat so N consecutive masks never consume N stack slots.
4. **Mask emission edge cases, opacity, and transform isolation:**
   - **No targets:** If a mask `Shape` has no following sibling nodes (`children[m + 1..]` is empty, or the immediate next sibling is also a mask `Shape`), emit nothing for that mask `Shape` (no empty `MASK_BEGIN`/`MASK_CONTENT`/`MASK_END` block). If `MASK_BEGIN` is skipped, no mask opcodes are emitted for an inert trailing mask, and if *no* active masks exist in a scene, draw output is unchanged from v1.0.
   - **Mask vs content opacity & blend:** Parent inherited `factor` (e.g., an enclosing `Group` with `opacity < 1` or ancestor opacity folding) flows **only** into the masked sibling slice (`factor`), while the mask `Shape` itself is emitted with `factor = 1.0` and `BlendMode::Normal` (without its own `Shape.blend`, because the mask renders coverage/luminance into an isolated mask layer). The mask `Shape`'s own `opacity` still applies normally via its `factor = 1.0 * mask_shape.opacity` (so an `alpha` mask at 0.5 opacity yields 50% mask strength, and ancestor opacity multiplies content once instead of squaring `opacity^2`). Note: emit `mask_shape` with `node_with_blend(false)` — its transform, its own `ClipPath`s, its opacity, and its fills/strokes render cleanly into the mask layer, completely isolated from content by `MASK_CONTENT` / `MASK_END`.
   - **Degenerate mask (`opacity <= 0`, non-finite transform, or unexpressible own `ClipPath`):** The mask produces zero alpha (`m = 0`). If `invert == false`, nothing inside `m` can show, so skip the entire masked sibling slice (matches Figma and avoids emitting useless draws). If `invert == true`, `1 - m = 1`, so skip the mask shape and emit the following sibling slice unmasked (exact mathematical match to `content * (1 - 0)`).
   - **Group opacity folding (`drawables`):** Count masked groups cleanly: if a `Group` with `opacity < 1` contains an active mask+content pair (`drawables > 0`), its single masked composite is wrapped inside `LAYER_BEGIN(group_opacity, normal)` ... `LAYER_END` when `drawables > 1`? Better and simpler: a `Group` (or any parent node with `opacity < 1`) containing any active mask always composes through `LAYER_BEGIN` if `drawables > 1` OR if the parent wraps a mask block (so a Group at opacity `0.5` containing a single masked Shape scales the final masked composite by `0.5`, and if `drawables == 1` with `factor = 0.5` on content, `content * 0.5 * mask = (content * mask) * 0.5` is ALREADY algebraically identical!). So existing `drawables > 1` + Call 4's rule (`mask` gets `1.0`, `content` gets `factor`) needs zero special-case Layer opening!
5. **Exact luminance-to-alpha formula (W3C CSS Masking / Rec. 709 premultiplied):** For unpremultiplied sRGB channels `(r, g, b, a)` in `[0, 1]` (or premultiplied `(pr, pg, pb, pa)` with `pr = r*a`), effective mask coverage is `m = clamp(0.2126*pr + 0.7152*pg + 0.0722*pb, 0, 1)` and inverted coverage is `1 - m`. Thus transparent pixels (`a = 0`) give `0` coverage (`1` when inverted), opaque white gives `1`, opaque pure green (`#00FF00`) gives `0.7152`, and 50% semi-transparent white gives `0.5 * 1.0 = 0.5`.
   - **`vbie-raster` (Rust):** Converts the premultiplied RGBA `Pixmap` rendered between `MASK_BEGIN` and `MASK_CONTENT` into a `tiny_skia::Mask`:
     - Alpha: `a[i] = pixmap_data[4*i + 3]`, inverted `255 - a`.
     - Luminance: from premultiplied `(pr, pg, pb)` bytes (`let l = ((0.2126 * pr + 0.7152 * pg + 0.0722 * pb).round().clamp(0.0, 255.0)) as u8`, inverted `255 - l`). Notice tiny-skia's `Pixmap` stores premultiplied `(pr, pg, pb, pa)`, so `0.2126*pr + ...` automatically equals `(0.2126*r + ...)*a` without division! Composites content offscreen back onto parent using `Mask` (`draw_pixmap(..., Some(&mask))` onto parent, OR compositing content with `Mask` via tiny-skia `Pixmap::draw_pixmap` with `clip` / `Mask`). Specifically: tiny-skia's `target.draw_pixmap(0, 0, content.as_ref(), &PixmapPaint::default(), Transform::identity(), Some(&combined_mask))` applies both the inherited clip and the computed `Mask` (intersecting `mask` with `clip` if `clip` was present at `MASK_BEGIN`) — clean, exact, zero edge artifacts beyond tiny-skia's single clip pass!
   - **`@vbie/web` (Canvas2D):** Uses two offscreen layer canvases from the pool (`maskCtx` and `contentCtx` at full backing size, under `MAX_LAYER_DEPTH`):
     - Between `MASK_BEGIN` and `MASK_CONTENT`: render into `maskCtx` inheriting `MASK_BEGIN`'s CTM (and NO clip leak from outer clip because outer clip is applied when compositing `contentCtx` back onto parent!). Wait — what if an outer clip was active at `MASK_BEGIN`? Parent's `target.clip` was active when `MASK_BEGIN` ran, and parent `target` is NOT modified during mask/content phases; when `MASK_END` draws `contentCtx` back onto `parent`, `parent`'s active clip clips the final masked composite cleanly!
     - At `MASK_CONTENT`: if mode is `luminance` or `luminance-inverted`, convert `maskCtx` in place via `getImageData` / `putImageData` replacing each pixel's alpha `d[i+3] = Math.round((0.2126 * d[i] + 0.7152 * d[i+1] + 0.0722 * d[i+2]) * (d[i+3] / 255))` (alpha masks skip `getImageData` completely — pure GPU!).
     - Between `MASK_CONTENT` and `MASK_END`: render into `contentCtx` with `MASK_BEGIN`'s CTM (same clean start as `MASK_BEGIN`).
     - At `MASK_END`: composite `maskCtx` onto `contentCtx` with `contentCtx.setTransform(1,0,0,1,0,0)`, `globalAlpha = 1`, `globalCompositeOperation = inverted ? 'destination-out' : 'destination-in'`, `drawImage(maskCtx.canvas, 0, 0)`, then draw `contentCtx.canvas` onto `parent` with identity transform (`source-over`, `globalAlpha = 1`) — so `parent`'s transform & clip stay intact and unpolluted!
   - **`vbie_flutter` (`dart:ui`):** Uses `Canvas.saveLayer` strictly on GPU (no `PictureRecorder`, no pixel readback, Skia & Impeller compatible):
     - On `MASK_BEGIN(mode)`:
       - Call `canvas.saveLayer(null, _defaultLayerPaint)` (outer composite layer isolating the mask + content operation, inheriting parent clip cleanly).
       - Call `canvas.save()` (isolates mask's internal transforms & `CLIP_PATH`s so they do NOT leak into `MASK_CONTENT`!).
       - If luminance (`mode == 1 || mode == 3`): call `canvas.saveLayer(null, Paint()..colorFilter = const ColorFilter.matrix([0,0,0,0,0, 0,0,0,0,0, 0,0,0,0,0, 0.2126,0.7152,0.0722,0,0]))` AND immediately `canvas.drawColor(const Color(0xFF000000), BlendMode.src)` so every pixel has premultiplied `(0, 0, 0, 1)` opaque black backing before mask shapes draw on top with `srcOver`! Why opaque black backing matters: Skia's `ColorFilter.matrix` operates on **unpremultiplied** RGBA; drawing `(r, g, b)` at `alpha = a` onto `(0, 0, 0, 1)` produces `(r*a, g*a, b*a, 1)` so luminance becomes `(0.2126*r + 0.7152*g + 0.0722*b)*a` exact! (Without black backing, semi-transparent red `#80FF0000` would unpremultiply back to `#FFFF0000` and lose its 0.5 alpha, yielding `0.2126` instead of `0.1063`!)
     - On `MASK_CONTENT`:
       - Pop any unclosed inner saves/layers back to the mask frame (if inside a valid mask phase).
       - If luminance: `canvas.restore()` (commits luminance-to-alpha layer onto outer layer).
       - `canvas.restore()` (pops the mask's `canvas.save()`, returning CTM & clip cleanly to `MASK_BEGIN`'s exact state!).
       - Call `canvas.saveLayer(null, Paint()..blendMode = inverted ? BlendMode.srcOut : BlendMode.srcIn)` so everything drawn between `MASK_CONTENT` and `MASK_END` is masked by the destination layer (`content` IN/OUT `mask`)! (Note `BlendMode.srcIn` keeps source colored pixels scaled by dest alpha; `BlendMode.srcOut` keeps source scaled by `1 - dest alpha`, both Porter-Duff exact on Skia and Impeller!)
       - Push content's transform/clip isolation (`canvas.save()` isn't strictly needed because outer `saveLayer` will restore, OR keep balanced count in `_stack`).
     - On `MASK_END`:
       - Unwind any inner unclosed saves/layers inside mask/content phase cleanly; if ended during mask phase without `MASK_CONTENT`, discard the mask (`drawColor(transparent, BlendMode.clear)` or skip outer layer via `BlendMode` / restore inner & clear before restoring outer); restore `srcIn`/`srcOut` layer (`canvas.restore()`) and outer layer (`canvas.restore()`).
6. **Unified replay stack, depth budget & hostile draw-list resilience:**
   - Each open mask reserves **2** layer slots toward `MAX_LAYER_DEPTH = 32` (so at most 16 nested masks, bounding offscreen memory across `vbie-raster`, Web, and Flutter identically). If `layers + 2 > MAX_LAYER_DEPTH` (or Web `createLayer` fails / zero-size canvas), `MASK_BEGIN` pushes a capped entry (behaving like `SAVE`), `MASK_CONTENT` restores inner entries back to it and pushes another `SAVE`-like separator (without opening offscreens), and `MASK_END` pops back to and pops that entry like `RESTORE`.
   - Unmatched `MASK_CONTENT` (not inside a mask's mask phase) is a no-op; unmatched `MASK_END` (no open mask on the stack) is a no-op; inner unclosed `SAVE`/`LAYER_BEGIN` opened inside the mask phase are unwound cleanly at `MASK_CONTENT`, and inner unclosed entries opened inside content phase are unwound cleanly at `MASK_END`.
   - `MASK_END` or end-of-buffer while a mask is still in its mask phase discards the incomplete mask (never compositing a half-built mask onto the parent) and restores parent state cleanly.
   - Layer collapse lookahead (`cmds[i + 1]`, `cmds[i + 2]`) only collapses `fill` / `stroke` / `image` followed by `layerEnd` (`DRAWS`), so it never collapses around mask opcodes.
7. **Hit testing unchanged:** Mask `Shape`s keep full geometry/bounds queries in `vbie-editor-core` (`hitTest`, `inRect`, `bounds`, snapping) so designers can select, move, resize, and edit them on the canvas; runtime `vbie_runtime::hit` pointer hit testing ignores masking (consistent with opacity and clipping in ADR-0007).
8. **Editor `tree` mask field & clean unset:** `Query::Tree` emits `"mask": "alpha"` or `"mask": "luminance"` on a `Shape` only when `maskMode` is `"alpha"` or `"luminance"` (omitting `"mask"` when `"none"` or on non-Shapes, preserving all existing `tree` JSON tests). Removing masking via `LayersPanel` ("Stop using as mask") or picking `None` in `DesignPanel` sets BOTH `maskMode: null` and `invert: null` in one `apply` batch so all mask properties are removed and saved files drop `minRuntime` back to `1.0`.

---

## Contracts (shared by every task)

### 1. Registry additions (`spec/registry.json`, Task 1)

```jsonc
// enums (all values since "1.1"):
{ "name": "MaskMode", "values": [
  { "name": "none", "value": 0, "since": "1.1" },
  { "name": "alpha", "value": 1, "since": "1.1" },
  { "name": "luminance", "value": 2, "since": "1.1" }
] }

// properties (in shapes range 100-199, NOT skippable):
{ "key": 115, "name": "maskMode", "kind": "enum", "enum": "MaskMode", "owners": ["Shape"], "default": "none", "since": "1.1" },
{ "key": 116, "name": "invert", "kind": "bool", "owners": ["Shape"], "default": false, "since": "1.1" }
```

- Format `major: 1, minor: 1` (unchanged). No changes to `groups` or `reserved`.
- Generated files updated solely by `cd core && cargo run -p vbie-codegen`:
  - `core/crates/vbie-schema/src/generated.rs`
  - `runtimes/web/src/generated/schema.ts`
  - `runtimes/flutter/lib/src/generated/schema.dart`

### 2. Draw list v1.1 wire format & types (Task 2)

| op | name | payload after opcode byte | debug text |
|---|---|---|---|
| `0x10` | `MASK_BEGIN` | `mode u8` (`0 = alpha`, `1 = luminance`, `2 = alpha-inverted`, `3 = luminance-inverted`) | `MASK_BEGIN <alpha\|luminance\|alpha-inverted\|luminance-inverted>` |
| `0x11` | `MASK_CONTENT` | none | `MASK_CONTENT` |
| `0x12` | `MASK_END` | none | `MASK_END` |

Unknown `mode` (`>= 4`) decodes as `DecodeError::UnknownValue { offset, field: "mask", value }` with Display `"unknown mask {value} at offset {offset}"` identically in Rust, TS (`DecodeError`), and Dart (`FormatException`).

```rust
// core/crates/vbie-draw/src/lib.rs & encoder.rs & decoder.rs
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawMaskMode {
    Alpha = 0,
    Luminance = 1,
    AlphaInverted = 2,
    LuminanceInverted = 3,
}
// Command variants:
MaskBegin(DrawMaskMode),
MaskContent,
MaskEnd,
// Encoder methods:
pub fn mask_begin(&mut self, mode: DrawMaskMode);
pub fn mask_content(&mut self);
pub fn mask_end(&mut self);
```

```ts
// runtimes/web/src/render/decode.ts
export type MaskMode = 0 | 1 | 2 | 3; // 0 alpha, 1 luminance, 2 alpha-inverted, 3 luminance-inverted
// Command union gains:
| { op: 'maskBegin'; mode: MaskMode }
| { op: 'maskContent' }
| { op: 'maskEnd' }
```

```dart
// runtimes/flutter/lib/src/render/draw_list.dart — DrawListSink gains:
void maskBegin(int mode); // 0 alpha, 1 luminance, 2 alpha-inverted, 3 luminance-inverted
void maskContent();
void maskEnd();
```

### 3. Editor UI & `tree` Query (Task 8)

```ts
// editor/src/core/types.ts — TreeNode gains:
export interface TreeNode {
  id: number;
  type: string;
  name: string;
  mask?: 'alpha' | 'luminance';
  children: TreeNode[];
}
```

- **Runtime masking fields in `PropsInfo`:** `props([shapeId])` already emits every owned property of `Shape` via `PROPS` in `props.rs`, so `maskMode` (`"none" | "alpha" | "luminance"`) and `invert` (`boolean`) appear automatically once regenerated! TS `PropInfo`/`DesignPanel` read `props.maskMode` and `props.invert`.
- **LayersPanel (`editor/src/panels/LayersPanel.tsx`):**
  - Each `Shape` row (`depth > 0 && node.type === 'Shape'`) opens a context menu on `onContextMenu` (`e.preventDefault()`, positioned clamped inside window) with `<div role="menu" aria-label="Layer menu" className="layer-menu">` containing `<button role="menuitem" ...>` labeled `"Use as mask"` (when `!node.mask`) or `"Stop using as mask"` (when `node.mask`).
  - Clicking `"Use as mask"` calls `onMask(node.id, true)` → `edit(() => core.apply([{ op: 'set', id, key: 'maskMode', value: 'alpha' }]))`.
  - Clicking `"Stop using as mask"` calls `onMask(node.id, false)` → `edit(() => core.apply([{ op: 'set', id, key: 'maskMode', value: null }, { op: 'set', id, key: 'invert', value: null }]))`.
  - Menu closes cleanly on item pick, `Escape` (window capture), outside `pointerdown` (window capture), `window` `blur`, scroll on tree/window, and unmount; disabled when `LayersPanel` is `inert` (Preview mode).
  - Masked `Shape` rows show a visible badge/icon (`<span className="layer-mask" aria-label={node.mask === 'luminance' ? 'Luminance mask' : 'Alpha mask'} title={...}>◐</span>`), matching theme CSS tokens.
- **DesignPanel (`editor/src/panels/DesignPanel.tsx`):**
  - When every selected object owns `maskMode` (`props.maskMode` present, and `props.invert` present):
    - Show `<label className="field"><span>Mask</span><select aria-label="Mask" ...>` with options `['none', 'None']`, `['alpha', 'Alpha']`, `['luminance', 'Luminance']` (plus disabled `Mixed` when `props.maskMode.mixed`, blurs on change).
    - Picking `'none'` runs `panelChange(() => ids.flatMap((id) => [{ op: 'set', id, key: 'maskMode', value: null }, { op: 'set', id, key: 'invert', value: null }]), 'commit')`.
    - Picking `'alpha'` or `'luminance'` runs `panelChange(() => set(ids, 'maskMode', mode), 'commit')`.
    - When at least one selected object has `maskMode != 'none'` (either `!mixed && value !== 'none'`, or `mixed`), show `<label className="field"><span>Invert</span><input type="checkbox" aria-label="Invert" ... /></label>` (setting `indeterminate = true` when `props.invert.mixed`, `onChange` commits `set(ids, 'invert', checked ? true : null)`). Neither control has a `◆` keyframe toggle (non-animatable).

---

## Review Focus

1. **Non-skippable `minRuntime: 1.1` & forward-compatibility:** Files without masks keep exact `version`/`minRuntime` (`1.0`/`1.0` for P1/P2, `1.1`/`1.0` for P3a button) and unchanged goldens; any file with `maskMode` or `invert` emits `version: 1.1, minRuntime: 1.1` and is rejected by pre-P3 `1.0` readers (`UnsupportedVersion`).
2. **Luminance × alpha accuracy across all 3 renderers:** Translucent colors (e.g. `#80FFFFFF` white at 50% alpha, `#80FF0000` red at 50% alpha) and anti-aliased edges must multiply luminance by alpha on `vbie-raster`, Canvas2D, and Flutter `dart:ui` (especially Flutter's opaque black backing layer under `ColorFilter.matrix`), verified by exact fixture conformance tests.
3. **Hostile & malformed draw lists:** Exceeding `MAX_LAYER_DEPTH` (`20+` nested masks), unmatched `MASK_CONTENT`/`MASK_END`, `MASK_BEGIN` followed immediately by `MASK_END` or EOF, unclosed `SAVE`/`LAYER_BEGIN` inside a mask or content block, and zero-size Canvas2D layers must never panic, throw, leak host canvas transforms/clips, or allocate past the budget.
4. **Mask isolation & transform/clip scoping:** Transforms, opacities, and own `ClipPath`s inside a mask `Shape` must not leak into masked content or square parent `Group` opacity; outer parent transforms and `ClipPath`s must clip the composited masked result identically.
5. **Editor UX, undo exactness & exit paths:** `"Use as mask"` / `"Stop using as mask"` menu closes on every exit path, cannot fire in Preview (`inert`), toggling back to None unsets both `maskMode` and `invert` in one undo step (`⌘Z` restores everything), and keyframe toggles never appear on Mask/Invert.

---

## File Structure

- `spec/registry.json`, generated `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart` — Task 1 (`MaskMode`, `Shape.maskMode`, `Shape.invert`)
- `core/crates/vbie-draw/src/{lib.rs,encoder.rs,decoder.rs,debug.rs}`, `decoder/*.rs`, `tests/contract.rs`, `runtimes/web/src/render/{decode.ts,decode.test?...}`, `runtimes/flutter/lib/src/render/{draw_list.dart,debug_dump.dart}`, `fixtures/golden/contract/drawlist.{bin,txt}`, `docs/adr/0004-draw-list-v1.md` — Task 2 (`0x10..0x12` opcodes + debug text + contract)
- `core/crates/vbie-runtime/src/{model/scene.rs,build/scene.rs,emit.rs,emit/mask.rs}`, `tests/{scene.rs,clip.rs}` — Task 3 (sibling mask grouping & emission)
- `core/crates/vbie-raster/src/{replay.rs,layer.rs,mask.rs}` — Task 4 (`vbie-raster` offscreen alpha/luminance mask replay)
- `runtimes/web/src/render/replay.ts`, `runtimes/web/test/{replay.test.ts,replay-robustness.test.ts}` — Task 5 (Canvas2D pooled offscreen mask replay)
- `runtimes/flutter/lib/src/render/replay_painter.dart`, `runtimes/flutter/test/{replay_painter_test.dart,draw_list_test.dart}` — Task 6 (Flutter `saveLayer` + `ColorFilter.matrix` + `srcIn`/`srcOut` mask replay)
- `fixtures/masks.vbie.json`, `fixtures/golden/masks/*`, `fixtures/golden-img/masks/*`, `fixtures/golden-img/overrides.json` (if measured AA diff needed), `core/crates/vbie-runtime/tests/golden.rs`, `core/crates/vbie-raster/tests/golden_img.rs`, `runtimes/web/test/conformance.test.ts`, `runtimes/flutter/test/conformance_test.dart`, `scripts/check-forward-compat.sh` — Task 7 (cross-runtime conformance & 1.0 rejection)
- `core/crates/vbie-editor-core/{src/query.rs,tests/query.rs}`, `editor/src/{core/types.ts,panels/LayersPanel.tsx,panels/DesignPanel.tsx,app/App.tsx,app/theme.css}`, `editor/test/{layers.test.tsx,design-panel.test.tsx,app.test.tsx}` — Task 8 (editor mask UI)
- `docs/progress/img/p3c-*.png`, `docs/adr/0007-state-machine.md`, `AGENTS.md`, `core/AGENTS.md`, `editor/AGENTS.md`, `docs/ROADMAP.md`, `docs/HANDOFF.md`, `docs/progress/2026-12-14-p3-results.html`, `docs/progress/2026-12-12-p3-progress.html` — Task 9 (walkthrough, ADR, P3 results page)

---

### Task 1: Registry & codegen for `MaskMode`, `Shape.maskMode`, and `Shape.invert`

**Files:**
- Modify: `spec/registry.json`, `core/crates/vbie-format/tests/json.rs`, `core/crates/vbie-format/tests/binary.rs`, `runtimes/web/test/schema.test.ts`, `runtimes/flutter/test/schema_test.dart`
- Regenerate via `vbie-codegen`: `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`

**Interfaces:**
- Consumes: `spec/registry.json`, `core/tools/codegen`.
- Produces: `vbie_schema::MaskMode` (`None=0`, `Alpha=1`, `Luminance=2`), `props::MASK_MODE = 115`, `props::INVERT = 116`, plus matching TS (`PROP.maskMode`, `MASK_MODE`) and Dart (`Prop.maskMode`, `Prop.invert`, `MaskMode`) constants, all with `since = (1, 1)` and `skippable = false`.

- [ ] **Step 1: Write failing tests**
  - `core/crates/vbie-format/tests/json.rs`:
    - `mask_props_round_trip_and_raise_min_runtime`: JSON with `Shape` (`maskMode: "luminance", invert: true`) reads and writes cleanly with `"version": "1.1"` AND `"minRuntime": "1.1"`; a plain `Shape` without those props still writes `"1.0"` / `"1.0"`.
  - `core/crates/vbie-format/tests/binary.rs`:
    - `mask_props_binary_round_trip_and_min_runtime`: binary encode/decode preserves `MaskMode::Alpha` / `MaskMode::Luminance` and `invert: true`, and rejects `minRuntime: 1.2` with `UnsupportedVersion` while accepting `minRuntime: 1.1`.
  - `runtimes/web/test/schema.test.ts`: `mask_keys` verifies `PROP.maskMode === 115`, `PROP.invert === 116`, and `MaskMode` values `{ none: 0, alpha: 1, luminance: 2 }`.
  - `runtimes/flutter/test/schema_test.dart`: `p3c mask keys` verifies `Prop.maskMode == 115`, `Prop.invert == 116`, and `MaskMode.luminance.value == 2`.
- [ ] **Step 2:** Run `cd core && cargo test -p vbie-format` → FAIL (missing properties `maskMode`/`invert`).
- [ ] **Step 3: Edit** `spec/registry.json` per Contract §1 and run:
  ```bash
  export PATH="/Users/nhat.cao/.nvm/versions/node/v24.11.0/bin:/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
  cd core && cargo run -p vbie-codegen
  ```
- [ ] **Step 4: Verify** `scripts/build-wasm.sh && scripts/build-editor-wasm.sh`, `scripts/check-all.sh` → PASS; existing goldens untouched.
- [ ] **Step 5: Commit** `feat(schema): add Shape.maskMode and Shape.invert in format 1.1`.

---

### Task 2: Draw list v1.1 mask opcodes across Rust, TS, and Dart

**Files:**
- Modify: `core/crates/vbie-draw/src/{lib.rs,encoder.rs,decoder.rs,debug.rs}` (and `decoder/` submodules if needed so files stay ≤ 400 lines), `core/crates/vbie-draw/tests/contract.rs`
- Modify: `runtimes/web/src/render/{decode.ts,decode.rs?}`, `runtimes/web/test/decode.test.ts`
- Modify: `runtimes/flutter/lib/src/render/{draw_list.dart,debug_dump.dart}`, `runtimes/flutter/test/draw_list_test.dart`
- Modify: `docs/adr/0004-draw-list-v1.md` (document v1.1 opcodes `0x10..0x12`)
- Regenerate: `fixtures/golden/contract/drawlist.{bin,txt}`

**Interfaces:**
- Produces Contract §2 (`DrawMaskMode`, `Command::MaskBegin/MaskContent/MaskEnd`, `Encoder::mask_begin/mask_content/mask_end`, TS `decode` ops `maskBegin`/`maskContent`/`maskEnd`, Dart `DrawListSink.maskBegin/maskContent/maskEnd`).

- [ ] **Step 1: Write failing tests**
  - `core/crates/vbie-draw/tests/contract.rs`: update `build()` to exercise all 4 `DrawMaskMode` values (`Alpha`, `Luminance`, `AlphaInverted`, `LuminanceInverted`), `mask_content()`, and `mask_end()`, and extend `contract_covers_everything()` to assert all 18 opcodes (`0x01..0x12`) and all 4 mask modes are present. Update unit tests in `vbie-draw` (`decoder.rs` / `debug.rs`): unknown mask mode `0x10, 4` → `DecodeError::UnknownValue { offset: 1, field: "mask", value: 4 }`; truncated `0x10` → `Truncated { offset: 1 }`.
  - `runtimes/web/test/decode.test.ts`: decode + `debugDump` match Rust on all 4 modes; unknown `0x10, 4` throws `unknown mask 4 at offset 1`.
  - `runtimes/flutter/test/draw_list_test.dart`: `walkDrawList` + `debugDump` match Rust on all 4 modes; unknown `0x10, 4` throws `FormatException('unknown mask 4 at offset 1')`.
- [ ] **Step 2:** Run `cd core && cargo test -p vbie-draw` → FAIL (`mask_begin` / variants missing).
- [ ] **Step 3: Implement** `0x10..0x12` in `vbie-draw`, `runtimes/web/src/render/decode.ts`, and `runtimes/flutter/lib/src/render/{draw_list.dart,debug_dump.dart}`; document `0x10..0x12` in `docs/adr/0004-draw-list-v1.md`. Regenerate contract golden **strictly** via:
  ```bash
  cd core && VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-draw --test contract
  ```
- [ ] **Step 4: Verify** `scripts/build-wasm.sh && scripts/build-editor-wasm.sh`, `scripts/check-all.sh` → PASS (specifically `conformance.test.ts` and `draw_list_test.dart` match `fixtures/golden/contract/drawlist.{bin,txt}` byte for byte).
- [ ] **Step 5: Commit** with `VBIE_GOLDEN_OK=1 git commit -m "feat(draw): add v1.1 mask opcodes across Rust, TS, and Dart"` (ruling recorded in ledger: deliberate contract golden addition for `0x10..0x12`).

---

### Task 3: Scene model & sibling mask emission (`vbie-runtime`)

**Files:**
- Create: `core/crates/vbie-runtime/src/emit/mask.rs`
- Modify: `core/crates/vbie-runtime/src/{model/scene.rs,build/scene.rs,emit.rs}`
- Modify: `core/crates/vbie-runtime/tests/{scene.rs,clip.rs}`

**Interfaces:**
- Consumes: `vbie_schema::MaskMode`, `props::{MASK_MODE, INVERT}`, `Encoder::mask_begin/mask_content/mask_end` (T1, T2).
- Produces: `ShapeDef::mask: Option<(vbie_schema::MaskMode, bool)>` (built in `build/scene.rs`, using `MaskMode` + `o.flag(props::INVERT)`), and sibling grouping emitter in `emit.rs` + `emit/mask.rs`.

- [ ] **Step 1: Write failing tests** (`core/crates/vbie-runtime/tests/scene.rs`)
  - `alpha_mask_wraps_following_siblings_and_hides_source`: Artboard with Rect A (`maskMode: "alpha"`), Rect B, Group C → emits `MASK_BEGIN alpha`, A (without visible draw in parent, at `factor = 1.0`, `BlendMode::Normal`), `MASK_CONTENT`, B + C, `MASK_END`.
  - `second_mask_starts_new_scope`: `[Mask1, Rect1, Mask2, Rect2]` emits two sequential non-nested `MASK_BEGIN..MASK_END` blocks.
  - `trailing_mask_with_no_targets_emits_nothing`: `[Rect1, Mask1]` emits only `Rect1` (no `MASK_BEGIN`).
  - `empty_or_invisible_mask_skips_targets_unless_inverted`: `Mask(opacity: 0, invert: false)` + `Rect` emits nothing; `Mask(opacity: 0, invert: true)` + `Rect` skips Mask and emits `Rect` unmasked; same when Mask has non-finite transform or unexpressible `ClipPath`.
  - `group_opacity_folds_into_masked_content_not_mask`: Group (`opacity: 0.5`) wrapping `[Mask(alpha, opacity: 1), Rect(solid #FFFF0000)]` emits Mask fill with `0xffffffff` (`factor = 1.0`) and Rect fill with `0x80ff0000` (`factor = 0.5`), and a two-child masked Group opens `LAYER_BEGIN 0.500 normal` once around the whole group.
  - `masked_shape_as_clip_source_still_works`: `Mask` referenced by another node's `ClipPath` still emits valid `CLIP_PATH` geometry.
- [ ] **Step 2:** Run `cd core && cargo test -p vbie-runtime --test scene` → FAIL (no mask opcodes emitted).
- [ ] **Step 3: Implement** `ShapeDef::mask` in `model/scene.rs` & `build/scene.rs`, and sibling-slice grouping + emission in `emit/mask.rs` & `emit.rs` (keeping files ≤ 400 lines; `clip.rs` tests keep passing untouched).
- [ ] **Step 4: Verify** `scripts/build-wasm.sh && scripts/build-editor-wasm.sh`, `scripts/check-all.sh` → PASS (existing fixture goldens byte-identical!).
- [ ] **Step 5: Commit** `feat(runtime): emit sibling mask scopes in vbie-runtime`.

---

### Task 4: Reference renderer mask replay (`vbie-raster`)

**Files:**
- Create: `core/crates/vbie-raster/src/mask.rs`
- Modify: `core/crates/vbie-raster/src/{layer.rs,replay.rs}`

**Interfaces:**
- Consumes: `Command::{MaskBegin, MaskContent, MaskEnd}`, `DrawMaskMode`, `MAX_LAYER_DEPTH = 32` (T2).
- Produces: `vbie_raster::render` handling all 4 mask modes (alpha, luminance, alpha-inverted, luminance-inverted) and hostile/malformed streams per Call 5 and Call 6.

- [ ] **Step 1: Write failing tests** (unit tests in `core/crates/vbie-raster/src/mask.rs` / `replay.rs`)
  - `alpha_and_inverted_alpha_mask_pixels`: solid/translucent mask over red rect → inside mask keeps rect alpha scaled by mask alpha, outside zero (and exact complement when `AlphaInverted`).
  - `luminance_mask_preserves_alpha_on_translucent_and_colored_pixels`:
    - Opaque white mask (`#FFFFFFFF`) → full coverage; opaque green (`#FF00FF00`) → `round(255 * 0.7152) = 182`; 50% translucent white (`#80FFFFFF`) → half coverage (~128); black (`#FF000000`) → 0 (and full coverage under `LuminanceInverted`).
  - `mask_isolates_internal_transform_and_inherits_outer_clip`: transform + `CLIP_PATH` inside mask do not leak into content; an active `CLIP_PATH` before `MASK_BEGIN` clips the final masked output.
  - `hostile_depth_and_malformed_mask_streams_are_safe`:
    - 20 nested `MASK_BEGIN` (exceeds `MAX_LAYER_DEPTH = 32` at depth 17) stops allocating layers and finishes without panic;
    - unmatched `MASK_CONTENT` / `MASK_END`, `MASK_BEGIN` + `MASK_END` (no `MASK_CONTENT`), unclosed `MASK_BEGIN` at EOF, and unclosed inner `SAVE`/`LAYER_BEGIN` inside mask/content unwind cleanly without panicking or leaking parent state.
- [ ] **Step 2:** Run `cd core && cargo test -p vbie-raster` → FAIL (unhandled `Command::MaskBegin` / compile error).
- [ ] **Step 3: Implement** `vbie-raster/src/mask.rs` (conversion of premultiplied `Pixmap` to `tiny_skia::Mask`, intersection with outer `clip` when compositing back) and unify stack tracking in `replay.rs` (`layers += 2` per active mask).
- [ ] **Step 4: Verify** `scripts/check-all.sh` → PASS; `vbie-raster` coverage ≥ 90%.
- [ ] **Step 5: Commit** `feat(raster): replay alpha and luminance masks in vbie-raster`.

---

### Task 5: Web Canvas2D mask replay (`@vbie/web`)

**Files:**
- Modify: `runtimes/web/src/render/replay.ts`, `runtimes/web/test/{replay.test.ts,replay-robustness.test.ts}`

**Interfaces:**
- Consumes: `@napi-rs/canvas` `ReplayHost`, `Command` variants (`maskBegin`, `maskContent`, `maskEnd`) from T2.
- Produces: pooled offscreen Canvas2D mask compositing in `Replayer` matching Call 5 and Call 6.

- [ ] **Step 1: Write failing tests** (`runtimes/web/test/replay.test.ts` & `replay-robustness.test.ts`)
  - Pixel-level tests with `@napi-rs/canvas` covering all 4 mask modes, semi-transparent luminance (`#80FFFFFF`, `#80FF0000`) & `#FF00FF00` luminance weight (`0.7152`), mask transform/clip isolation, outer clip preservation, and nested masks (`mask` inside `mask`).
  - Robustness tests: depth cap (17th nested mask does not call `createLayer` beyond `MAX_LAYER_DEPTH = 32`), `MASK_BEGIN` + `MASK_END` without `MASK_CONTENT` discards mask without drawing onto parent, unmatched `MASK_CONTENT`/`MASK_END` are no-ops, unclosed inner `SAVE`/`LAYER_BEGIN` unwind cleanly, zero-size `0×0` canvas acts as `SAVE` without throwing (`drawImage` on empty canvas guard), and layer collapse lookahead does NOT collapse across mask commands (`host` balances `save`/`restore`).
- [ ] **Step 2:** Run `pnpm --filter @vbie/web test` → FAIL (mask commands ignored/unhandled).
- [ ] **Step 3: Implement** mask stack entries (`maskPhase`, `maskCtx`, `contentCtx`, `layers` += 2, pooled via `this.layer(...)`, alpha GPU path + luminance `ImageData` conversion, `destination-in`/`destination-out`) in `runtimes/web/src/render/replay.ts` (keep file ≤ 400 lines; extract tiny `applyLuminance` helper cleanly if needed).
- [ ] **Step 4: Verify** `scripts/check-all.sh` → PASS.
- [ ] **Step 5: Commit** `feat(web): replay alpha and luminance masks in Canvas2D`.

---

### Task 6: Flutter `dart:ui` mask replay (`vbie_flutter`)

**Files:**
- Modify: `runtimes/flutter/lib/src/render/replay_painter.dart`, `runtimes/flutter/test/replay_painter_test.dart`

**Interfaces:**
- Consumes: `DrawListSink::{maskBegin, maskContent, maskEnd}` (T2).
- Produces: GPU-native `saveLayer` mask compositing (`ColorFilter.matrix` + black backing for luminance, `BlendMode.srcIn` / `BlendMode.srcOut` for content, depth cap 2 per mask toward `_maxLayerDepth = 32`).

- [ ] **Step 1: Write failing tests** (`runtimes/flutter/test/replay_painter_test.dart`)
  - Rasterize with `PictureRecorder.toImage(w, h)` and assert RGBA bytes:
    - Alpha & inverted-alpha masks (`#FFFFFFFF` / `#80FFFFFF` mask over `#FFFF0000` rect);
    - Luminance & inverted-luminance on opaque green (`#FF00FF00` → ~`182` alpha), opaque black (`#FF000000` → `0`), and **50% translucent white (`#80FFFFFF` → ~`128`, NOT `255`!)**;
    - Inner transform/clip inside mask isolated from content; outer `clipPath` clips final output;
    - Hostile/malformed streams: 20 nested masks respect `_maxLayerDepth`, unmatched `MASK_CONTENT`/`MASK_END`, missing `MASK_CONTENT` discards mask without leaking onto parent, inner unclosed `SAVE`/`LAYER_BEGIN` unwinds cleanly, and `canvas.getSaveCount()` returns to initial count on every frame!
- [ ] **Step 2:** Run `cd runtimes/flutter && VBIE_FFI_LIB=... fvm flutter test test/replay_painter_test.dart` → FAIL (mask methods unimplemented).
- [ ] **Step 3: Implement** `maskBegin`, `maskContent`, `maskEnd` cleanly in `runtimes/flutter/lib/src/render/replay_painter.dart` per Call 5 and Call 6.
- [ ] **Step 4: Verify** `scripts/check-all.sh` → PASS (`dart analyze --fatal-infos` clean).
- [ ] **Step 5: Commit** `feat(flutter): replay alpha and luminance masks in dart:ui`.

---

### Task 7: Conformance fixture, goldens, and `1.0` forward-compat rejection

**Files:**
- Create: `fixtures/masks.vbie.json`, `fixtures/golden/masks/*`, `fixtures/golden-img/masks/*`
- Modify: `fixtures/README.md`, `core/crates/vbie-runtime/tests/golden.rs`, `core/crates/vbie-raster/tests/golden_img.rs`, `runtimes/web/test/conformance.test.ts`, `runtimes/flutter/test/conformance_test.dart`, `scripts/check-forward-compat.sh`
- (If measured edge/luminance quantization requires it and a negative test proves blank/unmasked fails, update `fixtures/golden-img/overrides.json` with exact justification in `fixtures/README.md`.)

**Interfaces:**
- Consumes: Tasks 1–6 across Rust, TS, and Dart.
- Produces: `masks` conformance fixture exercising alpha, inverted alpha, luminance (including gradient + translucent colors + green/white/black), inverted luminance, nested group masks, sibling multiple masks, outer clip + masked group opacity, AND animated mask shape transform/opacity over `t0000..t1000` / `s0000..s1000`.

- [ ] **Step 1: Author** `fixtures/masks.vbie.json` (`320×240`, `version: "1.1"`, `minRuntime: "1.1"`) covering all mask cases above, register `"masks"` in `golden.rs`, `golden_img.rs` (`("masks", 320, 240)`), `conformance.test.ts` (update golden count `48` → `52` + negative test `a_missing_mask_fails_the_masks_tolerance` that drops `maskBegin`/`maskContent`/`maskEnd`), `conformance_test.dart` (same `52` count + negative test), and add a pre-P3 rejection check in `scripts/check-forward-compat.sh` verifying the old `1.0` `vbie-cli` **refuses** `fixtures/masks.vbie.json` with a non-zero exit code (`unsupported` / `minRuntime`) while still passing on `button.vbie.json`.
- [ ] **Step 2:** Verify conformance FAILS before generating `masks` goldens (`missing golden`).
- [ ] **Step 3: Generate goldens strictly via tools:**
  ```bash
  cd core
  VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden
  VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img
  ```
  Inspect `fixtures/golden/masks/*.txt` and `fixtures/golden-img/masks/*.png` visually with `read_file`. Run Web & Flutter conformance tests — measure pixel diffs (`countBeyond`); keep within default tolerance (`8/255, 5‰`) or document measured override + negative test if strictly justified.
- [ ] **Step 4: Verify** `scripts/check-all.sh` → PASS (all Rust, Web, Flutter, FFI, and forward-compat tests green; earlier fixture goldens untouched).
- [ ] **Step 5: Commit** with `VBIE_GOLDEN_OK=1 git commit -m "test(conformance): add masks fixture, goldens, and 1.0 rejection check"`.

---

### Task 8: Editor mask UI (`tree` query, `LayersPanel`, and `DesignPanel`)

**Files:**
- Modify: `core/crates/vbie-editor-core/src/query.rs`, `core/crates/vbie-editor-core/tests/query.rs`
- Modify: `editor/src/core/types.ts`, `editor/src/panels/LayersPanel.tsx`, `editor/src/panels/DesignPanel.tsx`, `editor/src/app/App.tsx`, `editor/src/app/theme.css`
- Modify: `editor/test/{layers.test.tsx,design-panel.test.tsx,app.test.tsx}`

**Interfaces:**
- Produces Contract §3 (`TreeNode.mask`, `LayersPanel` context menu `"Use as mask"` / `"Stop using as mask"` + mask badge icon, `DesignPanel` `Mask` select + conditional `Invert` checkbox, single undo steps, clean unset to `null` for `minRuntime: 1.0`).

- [ ] **Step 1: Write failing tests**
  - `core/crates/vbie-editor-core/tests/query.rs`: `tree_reports_shape_mask_mode_only_when_set` — plain Shape omits `"mask"`; Shape with `maskMode: "alpha"` / `"luminance"` reports `"mask": "alpha"` / `"luminance"`.
  - `editor/test/layers.test.tsx`: right-clicking a `Shape` row opens `"Layer menu"` with `"Use as mask"` → calls `onMask(id, true)`; right-clicking a masked Shape shows `"Stop using as mask"` and badge `Alpha mask` / `Luminance mask` → calls `onMask(id, false)`; right-clicking `Artboard`, `Group`, or `Image` does not enable `"Use as mask"`; `Esc`, outside `pointerdown`, `blur`, and scroll close the menu.
  - `editor/test/design-panel.test.tsx`: `Mask` select lists `None`, `Alpha`, `Luminance`; `Invert` checkbox appears only when masked; picking `Alpha` sends `{ op: 'set', id, key: 'maskMode', value: 'alpha' }`; picking `None` sends `[{ op: 'set', id, key: 'maskMode', value: null }, { op: 'set', id, key: 'invert', value: null }]`; mixed selection shows `Mixed` / indeterminate; no `◆` keyframe toggles on `Mask`/`Invert`.
  - `editor/test/app.test.tsx` (real WASM): toggling `"Use as mask"` on a Shape updates `core.tree()` with `mask: 'alpha'`, draws masked siblings in canvas draw list, `⌘Z` restores unmasked state (`minRuntime: 1.0`), and context menu cannot edit while in Preview (`inert`).
- [ ] **Step 2:** Run `cd core && cargo test -p vbie-editor-core --test query` and `pnpm --filter @vbie/editor test` → FAIL.
- [ ] **Step 3: Implement** `query.rs` (`tree()` emits `"mask"` on masked Shapes), rebuild editor WASM (`scripts/build-editor-wasm.sh`), update `types.ts`, `LayersPanel.tsx` (context menu + badge + exit-path listeners), `DesignPanel.tsx` (`Mask` select + `Invert` checkbox), `App.tsx` (`onMask` handler via `edit()`), and `theme.css` (menu & mask badge styles using theme tokens).
- [ ] **Step 4: Verify** `scripts/check-all.sh` → PASS (`vbie-editor-core` coverage ≥ 90%, `tsc --noEmit`, `eslint`, `vite build`, all tests green).
- [ ] **Step 5: Commit** `feat(editor): add layer mask context menu, tree badge, and design panel controls`.

---

### Task 9: Walkthrough, ADR-0007 `## P3c — Masks`, docs close-out, and P3 results page

**Files:**
- Create: `docs/progress/img/p3c-editor-masks.png`, `docs/progress/img/p3c-gallery-web.png`, `docs/progress/img/p3c-gallery-flutter.png`, `docs/progress/2026-12-14-p3-results.html`
- Modify: `docs/adr/0007-state-machine.md`, `AGENTS.md`, `core/AGENTS.md`, `editor/AGENTS.md`, `docs/ROADMAP.md`, `docs/HANDOFF.md`, `docs/progress/2026-12-12-p3-progress.html`

**Interfaces:**
- Consumes: Tasks 1–8.

- [ ] **Step 1: Full gate & P3 parity audit**
  - Run `scripts/check-all.sh`, `cargo tree -i vbie-editor-core --workspace -e normal`, verify `git status --porcelain fixtures` clean and lockfiles untouched.
- [ ] **Step 2: In-app walkthrough & 3 screenshots (`docs/progress/img/p3c-*.png`)**
  - Open `@vbie/editor` (headless Chrome `/tmp` profile or live browser) from an empty document: draw masked shapes using `"Use as mask"`, test `Alpha`, `Luminance`, and `Invert` in `DesignPanel` (plus toggling off cleanly with undo), verify live render in Preview, capture `p3c-editor-masks.png`, export temporary `fixtures/masks-editor.vbie`, validate (`vbie validate` → `minRuntime: 1.1`), verify identical render in `web-gallery` (`p3c-gallery-web.png`) and `examples/flutter-gallery` on iOS Simulator (`p3c-gallery-flutter.png`), then delete `fixtures/masks-editor.vbie` and clean simulator/examples state (`git status --porcelain fixtures examples` empty). Visually inspect all 3 PNGs via `read_file`.
- [ ] **Step 3: Documentation & P3 results page**
  - Update `docs/adr/0007-state-machine.md` (`Status: Accepted (P3a, P3b, P3c)`, append `## P3c — Masks` covering Calls 1–8 with reasons, Review Focus 1–5 rulings, and known limitations; remove P3c from `### Deferred`).
  - Update `AGENTS.md` (P3 done; next P4 or P6 per owner), `core/AGENTS.md` (document `emit/mask.rs`, `vbie-raster/src/mask.rs`, and v1.1 non-skippable mask invariant), `editor/AGENTS.md` (`LayersPanel` context menu + `DesignPanel` Mask/Invert rules), `docs/ROADMAP.md` (P3c ✅ done, P3 complete), and `docs/HANDOFF.md`.
  - Write the standalone Vietnamese **P3 results page** `docs/progress/2026-12-14-p3-results.html` (matching `docs/progress/2026-12-12-p2-results.html` quality: summary KPIs across P3a+P3b+P3c, engine/editor/masks results tables, conformance proof, gallery screenshots across P3a/P3b/P3c, known limitations, links to ADR-0007 and docs) and verify its `<script>` and all image links cleanly.
  - Update `.sdd/2026-12-14-vbie-p3c-masks/progress.md` and `docs/progress/2026-12-12-p3-progress.html` marking P3c & all of P3 complete.
- [ ] **Step 4: Final gate & independent review**
  - Run `scripts/check-all.sh` → `check-all: ok`, verify all markdown/HTML links resolve on disk, commit locally, generate review diff with `scripts/sdd/mkdiff.sh`, run independent `research` reviewer per `docs/process/reviewer.md`, and fix any findings until `Approved`.
- [ ] **Step 5: Commits** `docs: record P3c masks ADR and agent docs` and `docs(progress): publish P3 results page and close P3c`.
