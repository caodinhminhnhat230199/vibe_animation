# fixtures

Sample animation files and the goldens every runtime is tested against. Never edit a golden by hand; rewrite it with its test and `VBIE_UPDATE_GOLDEN=1`, inspect it, commit it.

## Fixtures and artboards

Both galleries (`examples/web-gallery`, `examples/flutter-gallery`) list every `*.vbie` and `*.vbie.json` file in this directory in a dropdown; adding a fixture here adds it to them.

| file | artboard(s) | size |
|---|---|---|
| `animation.vbie.json` | `Animation` | 400 × 400 |
| `auto-layout.vbie.json` | `LayoutCard` | 320 × 160 |
| `lock-toggle.vbie.json` | `Lock` (state machine `Lock`) | 320 × 320 |
| `bounce.vbie.json`, `bounce.vbie` | `Main` | 200 × 200 |
| `button.vbie.json`, `button.vbie` | `Button` (state machine `Button`) | 200 × 200 |
| `clip.vbie.json` | `Clip` | 320 × 240 |
| `components-vm.vbie.json` | `Main` | 320 × 160 |
| `effects.vbie.json` | `Effects` | 400 × 400 |
| `groups.vbie.json` | `Groups` | 400 × 400 |
| `images.vbie.json` | `Images` | 320 × 160 |
| `kitchen-sink.vbie.json`, `kitchen-sink.vbie` | `Main`, `B` | 400 × 400, 200 × 200 |
| `loading-success.vbie.json`, `loading-success.vbie` | `LoadingSuccess` | 200 × 200 |
| `masks.vbie.json` | `Masks` | 320 × 240 |
| `mesh-rig.vbie.json` | `Main` | 320 × 240 |
| `mesh-image-arm.vbie.json` | `Main` | 240 × 160 |
| `paint.vbie.json` | `Paint` | 320 × 320 |
| `rig-ik.vbie.json` | `Main` | 360 × 240 |
| `layer-effects.vbie.json` | `Layer effects` | 320 × 200 |
| `multi-effects.vbie.json` | `Multi effects` | 320 × 200 |
| `rig-skin.vbie.json` | `Main` | 360 × 240 |
| `shapes.vbie.json` | `Shapes` | 320 × 320 |
| `text.vbie.json` | `Main` | 360 × 240 |

`lock-toggle.vbie.json` is built by agent tools only (`core/crates/vbie-editor-core/tests/lock_toggle.rs`, the V3 padlock brief); rewrite it with `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-editor-core --test lock_toggle`.

`loading-success.*` and `button.*` are built by scripts of editor-core commands (`core/crates/vbie-editor-core/tests/{loading-success,button}.commands.json`), never by hand. Rewrite the fixture first, then its draw-list, scenario and image goldens (in `core/`):

```bash
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-editor-core --test loading_success   # or --test button
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test scenario
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img
```

`button.*` (idle / hover / pressed / success, events `press` and `success`) is version 1.1 with minRuntime 1.0, and its first animation is `Idle`. What is checked: `scripts/check-forward-compat.sh [rev]` (default 573fa0f, the last pre-P3 commit; `OLD_CLI=<path>` skips the build) builds that commit's `vbie` CLI, which must `validate` both button files (exit 0) and print the same `dump --time t --size 200x200` as today's CLI for t = 0, 0.25, 0.5, 1 (no state machine: the first animation). `forward_compat.rs` checks in Rust that removing every 400–499 object leaves those four dumps unchanged.

`legacy/bounce-0.1.vbie.json` is the P0 format (migration test). `decode-errors.txt` and `debug-num-vectors.txt` are shared decoder and debug-text vectors; Rust is the oracle.

## Draw-list goldens

`golden/<dir>/{t,s}{0000,0250,0500,1000}.{bin,txt}`, one dir per fixture's first artboard plus `kitchen-sink-B` (artboard `B`), drawn at the artboard size with `Fit::Contain`. `t####` is a fresh instance advanced by the time and drawn once (it carries the path and image definitions); `s####` is one instance advanced in sequence through the four times. `golden/contract/drawlist.{bin,txt}` is the byte-level decoder contract, encoded command by command in `vbie-draw` (not drawn from a fixture). Written with (in `core/`):

```bash
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-draw --test contract   # contract only
```

## Image goldens

`golden-img/<dir>/t{0000,0250,0500,1000}.png`: the reference renderer (`vbie-raster`, tiny-skia) replaying each `t####.bin` at the artboard size it was drawn for (16 dirs × 4 = 64 PNGs, all ≤ 400 × 400). `contract` has no image golden, and `s####` frames draw the same picture as their `t####` and are skipped. The Rust check is exact pixel equality. Written with (in `core/`):

```bash
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img
```

`vbie render-png <file> --time <s> --size WxH --out <png>` renders any frame the same way.

## Scenarios

`scenarios/<name>.json` drives a state machine through a scripted interaction (plan P3a Call 12):

```jsonc
{
  "fixture": "button.vbie.json",          // file in fixtures/
  "artboard": "Button",                   // optional; default the first
  "stateMachine": "Button",
  "view": { "width": 200, "height": 200, "fit": "contain" },   // contain | cover | fill
  "initialEvents": [],                    // optional, default []
  "steps": [
    { "actions": [{ "pointer": "move", "x": 100, "y": 100 }], "advance": 0.05, "events": [] }
  ]
}
// action: { "pointer": "down" | "up" | "move" | "leave", "x"?: 0, "y"?: 0 } | { "setBool": name, "value": bool }
//       | { "setNumber": name, "value": number } | { "fireTrigger": name }
// "actions", "advance" (seconds) and "events" default to [], 0 and [].
```

Runner protocol, identical in Rust, TS and Dart: create the instance; `invalidate_paths()`; draw → frame `00`; drain → must equal `initialEvents`. Then for step `i` (1-based): apply its actions in order (an action that returns false fails the runner); `advance(step.advance)`; `invalidate_paths()`; draw → frame `i` (two digits); drain → must equal `step.events`. Every frame stands alone (it carries all path and image definitions), so `vbie-raster` renders it directly.

Every `scenarios/*.json` is run; its `golden-scenario/<name>/` holds exactly `NN.{bin,txt,png}` per frame, rendered at the scenario's `view` size. Goldens: `golden-scenario/<name>/NN.{bin,txt,png}` (`button`: 11 frames — frame 10 stays idle only if the `exit` listener ran on `leave`; `button-fast-click`: 5 frames; `button-trigger-mix`: 8 frames; `button-occlusion`: 4 frames). Scenario helper `.vbie.json` assets live under `scenarios/assets/`. The `.bin`/`.txt` come from `cargo test -p vbie-runtime --test scenario`, the `.png` from `cargo test -p vbie-raster --test golden_img` (both with `VBIE_UPDATE_GOLDEN=1` to rewrite). The TS and Dart runners compare their live bytes with the `.bin` (byte equality) and replay the `.bin` against the `.png` with the conformance rule below, tolerance key `<name>`.

## Conformance rule

The Web (Canvas2D) and Flutter (`dart:ui`) replays are compared with the image goldens. Render protocol: a canvas the golden's size, device pixel ratio 1, transparent; replay the `t####.bin` once (defines paths, starts image decodes), await `imagesReady`, clear, replay the same bytes again, read back straight RGBA8.

Comparison (TS and Dart identical): premultiply both images, `p = (c × a + 127) div 255`; a pixel is *beyond* when any channel differs by more than `maxChannelDiff` (8); the frame passes when `beyond × 1000 ≤ maxBeyondPermille (5) × width × height`.

Per-dir overrides live in `golden-img/overrides.json` as `{"<dir>": {"maxChannelDiff": n, "maxBeyondPermille": n, "reason": "…"}}`. Every key there must be listed below with its reason.

## Image tolerance overrides

- `bounce`: maxBeyondPermille 6 (maxChannelDiff stays 8). Anti-aliased edge coverage only: Skia (@napi-rs/canvas) and tiny-skia quantize edge coverage differently; no interior pixel differs. Only the rotated t0250 frame exceeds the default (5.3 permille).
- `shapes`: maxBeyondPermille 7 (maxChannelDiff stays 8). Anti-aliased edge coverage only: Skia (@napi-rs/canvas) and tiny-skia quantize edge coverage differently; no interior pixel differs. Worst frame 5.7 permille.
- `effects`: maxBeyondPermille 10 (maxChannelDiff stays 8). Anti-aliased edge coverage only: Skia (@napi-rs/canvas) and tiny-skia quantize edge coverage differently; no interior pixel differs. Dashed and thin strokes; worst frame 8.3 permille.
- `kitchen-sink`: maxBeyondPermille 16 (maxChannelDiff stays 8). The rotated image 1 border inside the 0.7 layer: tiny-skia draw_pixmap draws image edges aliased (reference alpha only 0 or 178, ADR-0004), Canvas2D smooths them (about 28 px per frame, diff 64-123); plus 2 isolated Skia anti-aliasing overshoot pixels on a curved fill and a round join, and ordinary edge coverage differences. Worst frame 13.9 permille.
- `images`: maxChannelDiff 28 (maxBeyondPermille stays 5). Skia (@napi-rs/canvas) bilinear sampling is quantized (about 1/16 weight steps) while tiny-skia's f32 bilinear is smooth, so interior pixels of the 20-40x upscaled 2x2 PNGs differ by up to 26 (premultiplied, alpha identical, independent of imageSmoothingQuality; ADR-0004). maxChannelDiff 28 absorbs that with the default 5 permille, so a missing image (even the 40x40 JPEG, 31 permille) fails. Worst frame at 28: 0 permille (Web), 2.3 permille (Flutter t0250).
- `loading-success`: maxBeyondPermille 7 (maxChannelDiff stays 8). Anti-aliased edge coverage only: Skia (@napi-rs/canvas, Flutter) and tiny-skia quantize edge coverage differently along the thick round-capped strokes (the trimmed spinner arc, the check); no pixel that is opaque in both images differs (largest edge difference 61 on the near-horizontal top and bottom of the arc). t0250 and t1000 exceed the default: 6.3 / 6.35 permille (Web), 6.225 / 6.35 permille (Flutter); t0000 1.45 / 1.475, t0500 0.7 / 0.7. A blank t0000 (only the short spinner arc, 435 inked pixels) scores 10.9 permille, well above 7, so a runtime that drops the stroke fails (`a_missing_stroke_fails_the_loading_success_tolerance`, Web and Flutter).
- `text`: maxBeyondPermille 36 (maxChannelDiff stays 8). Anti-aliased edge coverage only: Skia (@napi-rs/canvas, Flutter) and tiny-skia quantize subpixel AA edge coverage differently across dense 14-28pt glyph cubic outlines and Vietnamese diacritics; no solid glyph interior differs. Worst frame ~31.7 permille (2737/86400 px on Web t0000); dropping fills fails (`a_missing_text_fill_fails_the_text_tolerance` / `a missing fill fails the text tolerance`).
- `lock-toggle`: maxBeyondPermille 8 (maxChannelDiff stays 8). Anti-aliased edge coverage along many small curved edges (stars, the shockwave ring, trimmed round-capped pop lines, the cubic shackle); worst Web scenario frames 03/04 at 5.6 and 6.0 permille. Not checked pixel by pixel.
- `rig-skin`: maxBeyondPermille 7 (maxChannelDiff stays 8). Anti-aliased edge coverage only along the stroked cubic SkinnedLimb and HandBadge outlines; no interior pixel differs (worst frame t0250: 6.37 permille Web, 6.28 permille Flutter). Dropping the gradient fillLinear fails (`a_missing_skinned_fill_fails_the_rig_skin_tolerance` / `a missing fillLinear fails the rig-skin tolerance`).
- `rig-ik`: maxBeyondPermille 6 (maxChannelDiff stays 8). Anti-aliased edge coverage only along the cubic GuidePath stroke and curved ArmSkin/FABRIK outlines; no interior pixel differs (worst frame t0500: 5.63 permille Web, 5.57 permille Flutter). Dropping the gradient fillLinear fails (`a_missing_ik_arm_fill_fails_the_rig_ik_tolerance` / `a missing fillLinear fails the rig-ik tolerance`).
- `mesh-image-arm`: maxBeyondPermille 6 (maxChannelDiff stays 8). Outer silhouette edge coverage only: Canvas2D (@napi-rs/canvas) expands each textured triangle clip 0.55 px outward along its edge normals (clamped miter) to seal internal seams seamlessly (0 interior pixels differ), versus tiny-skia `anti_alias: false` and Flutter `drawVertices`. Worst frame t0250: 5.57 permille (214 edge px, 0 interior px) on Web; Flutter passes at default 5 permille.
