# vbie backlog — open items (state 2026-12-17, end of P6)

Everything that is known, open and not part of a current plan. It is compiled from the ADRs (0001–0009), the archived decision ledgers (`docs/process/ledgers/`) and `docs/HANDOFF.md`. The roadmap is in `docs/ROADMAP.md`.

**Priority**
- **P1**: fix before the next release-quality milestone.
- **P2**: nice to have.
- **Later**: only when needed.
- **(unclear)**: an old carry never explicitly closed. Check the code before you work on it, and delete the line if it is already fixed.

**How to use**
- Pick items into a plan task, or into a final fix wave.
- When fixed, delete the line in the same change, and mention it in the ledger.
- Add new deferred items here at the end of each part.

## 1. Engine / runtime (Rust core)
- P1 — **An instant click skips Pressed.** Pointer events between two frames are applied together at the next advance, so the `press` state and event are skipped. Decide whether the engine should apply them in order with an intermediate step. (ADR-0007)
- P1 — **A trigger fired during a non-interruptible mix is dropped.** For example, the button's Any→Success transition is blocked for 0.15 s. Either document a bool pattern or queue the trigger. (ADR-0007)
- P1 (unclear) — **Chord tables use too much transient memory.** Measuring cubics builds tables of up to 100 f32 per cubic, about 250 MB transient before the effect budget check. (ledger P1c T1)
- P2 — **Seam where a dash crosses a closed contour's start.** It shows with round or square caps. Compare against Skia `SkDashPath`. (ADR-0004, ledger P1b T5)
- P2 — **Composed matrices can overflow.** Finite local matrices can overflow when composed on the platform; the non-finite guard is per node only. (ledger P1b T7)
- P2 — **Per-frame allocation in trim and dash:** one Vec per cut piece. (ledger P1b T5)
- P2 — **`hitTest` and `inRect` ignore the artboard clip.** (ledger P2a T5)
- Later — **Dotted lines draw nothing.** A dash of length 0 with round caps is dropped. (ADR-0004)
- Later — **Seam cap on sequential multi-contour trim** when it wraps. (ADR-0004)
- Later — **`sample()` can produce a NaN pose** when key times are near ±3.4e38 (f32 ratio). (ledger P0)
- Later — **Odd results on extreme easing inputs.** `lerp_color` with a NaN progress gives transparent; infinite damping is treated as undamped. (ledger P1b T6)
- Later — **Image asset handling.**
  - `define_image` casts the size with `as u32`, so assets over 4 GiB are truncated.
  - An unknown mime type is treated as png.
  - Image ids are derived in two places.
  (ledger P1b)
- Later — **Hit testing has no occlusion or opacity/clip awareness**, so overlapping listener targets all hit. (ADR-0007)
- Later — **The listener node budget is a flat cap.** Store subtrees as node ranges if real files hit it. (ADR-0007)
- Later — **Hostile listener files are slow but bounded:** 256 listeners × a 4097-node group × 32 events costs 267 ms per advance. (ADR-0007)
- Later — **A singular world matrix gives an AABB with rotation 0.** Hit-test flattening uses a fixed 16 segments. (ADR-0006)
- Later — **The decoder does not check that verb point demand matches `pointCount`.** (ledger P0 T1)
- Later — **A state-machine instance marks every animated path dynamic** (per-frame cost). (ADR-0007)
- Later — **Pole targets and cyclic-constraint validation warnings.** `IKConstraint` uses local bone angles + `invertDirection` without a dedicated pole target, and cyclic constraint graphs fall back deterministically to file order without emitting a warning in `vbie validate`. (ADR-0008 P4c)

## 2. Format / draw list
- Later — **Triangle/image mesh deformation and `0x13 VERTICES`.** P4b deforms PointsPath outlines through `UPDATE_PATH`; a triangle/image mesh needs a new draw-list replay contract across Rust, Web and Flutter. (ADR-0008 P4b)
- P2 — **`check_types` indexes `objs[index[&target]]` and relies on an invariant.** Use `get()`. (ledger P1a T4)
- P2 (unclear) — **A skipped object whose id collides with a live id kills the live object's holders.** (ledger P1a T4)
- P2 (unclear) — **JSON loses the id of an unknown-type object with a duplicate known key**, so its children error instead of being dropped. Binary keeps the id. (ledger P1a)
- P2 (unclear) — **Generated Dart enums `BlendMode`, `StrokeCap` and `StrokeJoin` collide with dart:ui names.** Import them with a prefix. (ledger P1b T1)
- Later — **Codegen validation gaps.**
  - The reserved-range check truncates with `as u16`.
  - There is no keyword or collision check for some generated identifiers.
  - Extra registry validation rules are untested.
  - The owner error lacks the property name.
  (ledger P1a T1)
- Later — **Binary reader and writer gaps.**
  - A truncated varuint reports `BadVarint`.
  - The bool and bytes kinds are untested.
  - `write_binary` writes counts with `as u32`.
  (ledger P1a T2)
- Later — **JSON reader and writer gaps.**
  - `write_json` drops unknown keys silently; document it.
  - Form feed is accepted as whitespace.
  - No deep-nesting garbage test.
  (ledger P1a T3)
- Later — **Skipped-id gaps.** Undecodable skipped ids cannot seed orphan dropping, and there is no binary orphan-drop test. (ADR-0003)
- Later — **No unified warning report in `vbie validate`.** (ADR-0004/0007)
- Later — **ADR-0004 decisions freeze after the first public release.** Every call in it becomes a format evolution under ADR-0003. (ADR-0004)

## 3. Web / React runtime
- P2 — **The public `VbiePlayer.pointer()` is not gated by pause.** The DOM forwarding path is. (ADR-0007)
- P2 — **Pen hover can flicker.** A pen gets Up then Leave on lift. (ADR-0007)
- P2 — **Ticker test cleanup.** `unstub` is not in a `finally`, and the wasm-test skip path is untested. (ledger P1c T11)
- P2 — **TS decode-error tests lack** UPDATE_PATH and stroke-stop vectors. (ledger P1c T3)
- Later — **The FpsMeter shows a low minimum after the tab is backgrounded.** (ledger P0 T7)
- Later — **Web gallery nits:** it bundles non-fixture files and has a default-fixture fallback. (ledger P1c T13)

## 4. Flutter runtime
- P2 — **`shouldRepaint` is always true.** No reassemble or repaint-gating tests. (ledger P0 T8)
- P2 — **`SizedBox.expand` under unbounded constraints**, and a failed source swap keeps the old animation. (ledger P0 T8)
- P2 — **Errors are swallowed or silent.** `PlatformException` is swallowed, and a decode failure only logs in debug. (ledger P0 T9, P1c T9)
- P2 — **The conformance test leaks images**, and the tolerance parsers differ on edge values. (ledger P1c T10)
- P2 — **Shared tolerance overrides are loose for Dart** (images 40‰ against 2.3‰ measured). Consider per-runtime overrides. (ledger P1c T10)
- P2 (unclear) — **`PaintView` fields are public, mutable and go stale across paints.** (ledger P1c T4)
- Later — **Tests hard-code the `../../fixtures` path**, and the podspec `EXCLUDED_ARCHS` note. (ledger P1c, P0)

## 5. FFI / bindings
- P2 (unclear) — **Crate-wide `#![allow(unsafe_code)]`, SAFETY comment placement, and the panic branch of `vbie_draw_list`**, which should invalidate paths. (ledger P0 T5)
- P2 (unclear) — **The `EMPTY` buffer pointer is NULL when len is 0**, and the header does not document it. (ledger P0 T5)
- Later — **cbindgen logs `Skip EMPTY`, and CI builds cbindgen from source.** (ADR-0007, ledger P0)

## 6. Editor UI
- Later — **Brush weight painting and direct Bone length/rotation handles.** P4b has numeric vertex weights and drag-to-create Bone; painting and post-creation handles need their own interaction design and tests. (ADR-0008 P4b)
- Later — **Visual canvas drag gizmos for constraints.** `ConstraintsSection` displays a dashed link + target marker on canvas and numeric/target edits in the inspector; dedicated drag handles for `distance`, `pathOffset`, and aim/rotation offset angles are deferred. (ADR-0008 P4c)
- P1 — **No unsaved-changes check or open re-entrancy guard.** Opening a file silently replaces unsaved edits. (ledger P2a/P2b)
- P1 — **Shapes created in Animate mode under an animated parent land at the parent's base pose.** (ADR-0006)
- P1 — **`place`, `group`, `ungroup` and paste write base values and do not rewrite keyframes.** An animated node keeps its world position only at its base pose. (ADR-0006)
- P2 — **Rotation limits.**
  - Rotating several nodes from the ⟳ field cannot key a full 360°.
  - A single rotate drag past 180° keys the nearest equivalent rotation.
  (ADR-0006)
- P2 — **No canvas handles for gradient start, end, center or radius.** (ADR-0006)
- P2 — **Vertices cannot be converted between straight and cubic.** (ADR-0006)
- P2 — **Snapping guide issues.**
  - Under ⇧ proportional or square resize, a guide shows the line the edge left.
  - The free-axis guide span is offset under ⇧ lock.
  - There are no guide tests.
  - Snapping uses exact-equality checks; add an epsilon.
  (ledger P2b T8)
- P2 — **DPR change is not tracked** by matchMedia in the browser (unit test only). (ledger P2a T9)
- Later — **Only the first artboard is editable.** (ADR-0006)
- Later — **SVG import skips some content**: masks, filters, patterns, images, text and clips that are not a single path. They are counted in the import report. (ADR-0006)
- Later — **A pasted outside reference may bind to an id reused after a delete** in the same session. (ADR-0006)
- Later — **`inRect` selects an edge-touching zero-area box.** (ledger P2b T3)
- Later — **Small duplicates:** the typed-draft latch, the Rust `NewObject` builders and tree `find`. (ledger P2b)

## 7. Editor core / AI foundations

- Later — **Turn image references into rig-ready assets.** Trace flat-color artwork into editable SVG paths and groups. For painted artwork, segment foreground parts into transparent PNG layers and import those as `ImageAsset` / `Image` objects with editable transforms and rig attachment points. Establish acceptance fixtures for both paths. Native blur and glow require a cross-runtime rendering design under [Roadmap P5](ROADMAP.md).
- Later — **Share subtree-copy expansion limits before enabling external browser planners.** MCP bounds subtree copies before expansion. The browser's built-in planner does not propose them. Move the preflight into shared tool dispatch before expanding the browser integration beyond the built-in planner. (P6 final review)
- P1 — **Choose a live provider and deployment policy before hosted use.** Agree on provider, authentication, cost and document-data handling. Run a separate live evaluation with the chosen model. (ADR-0009)
- P2 — **Every change rebuilds the whole preview.** It also re-queries the tree and props, resends images, and validates a clone. The upgrade is an incremental rebuild. (ADR-0006)
- Later — **`edit/mod.rs` coverage is 84%** (debug-assert branches). The delete survivor scan and `set_parent` assume ordering. (ledger P2a)
- Later — **`new`/`seek` setup is duplicated.** (ledger P2a T1)
- Later — **The replayer never frees paths after a rebuild** (bounded by the max id). (ledger P2a T5)

## 8. Testing / CI / tooling
- P1 — **ADR-0002 is still "Proposed".** Update it once device numbers exist. (ADR-0002)
- P2 — **Forward-compat depends on commit `af0525f` (tip of `feat/p2-editor`) staying reachable.** Keep that branch on `origin`, or vendor the old CLI. (ADR-0007)
- P2 — **wasm-pack is uncached in CI and wasm-opt is disabled.** (ADR-0002)
- P2 (unclear) — **The iOS CI step should enable SPM explicitly**, and Package.swift and the podspec need comments. (ledger P1c T12)
- P2 (unclear) — **Golden overrides:** a misspelled override key must fail. Also, `render-png` accepts `+5x5`. (ledger P1c)
- P2 — **Kitchen-sink fixture gaps.** The update test is weak; artboard "B" is never drawn; there is no JPEG and no EXIF JPEG fixture. (ledger P1b/P1c)
- P2 — **No lifecycle unit test for VbiePlayer.** (ledger P0 T6)
- Later — **Some files are over about 400 lines**: registry.rs, decoder.rs, instance.rs. (ledger P1)
- Later — **Weak tests in a few places.**
  - Radial and multi-stop strokes are covered only by goldens.
  - Some tests assert only verbs.
  (ledger P1b)
- Later — **The `ci.yml` comment says rust-toolchain is in `core/`**; it is at the repo root. (ledger P0)

## 9. Performance
- P1 — **Real-device fps is unmeasured.**
  - ProMotion iPhone: target average ≥ 115 fps and raster p90 ≤ 8.3 ms.
  - 90/120 Hz Android.
  - Safari on iOS.
  (ADR-0002)
- P1 — **10- and 50-player grids have not been run on devices.** Re-measure 50 players in a visible browser window. (ADR-0002)
- P1 — **Android high refresh rate needs on-device confirmation.** (ADR-0002)
- P2 — **The layer pool never shrinks**, and a `drawImage` throw in `pop()` leaves saves unbalanced. (ledger P1c T7)
- Later — **Layer collapse uses a one-command lookahead only.** (ADR-0004)

## 10. Manual checks still owed (no automated test)
- P1 — **Real system clipboard** ⌘C/⌘V in the editor.
- P1 — **Real File System Access pickers** for open, save and export.
- P1 — **macOS color panel focus mid-drag.** It could split one drag into two undo steps.
- P1 — **Flutter Impeller rendering** (gradients and the rest).
- P1 — **Real-device fps**, a side-by-side of web and Flutter, and Android 90/120 Hz applied.
- P2 — **DPR change** when moving to another display.
- P2 — **50-player browser check** in a visible window.

## 11. Limitations accepted by design (keep documented, not bugs)
- **Path effects:** trim and dash apply to Strokes only; only the first of each, and trim runs before dash. (ADR-0004)
- **Budgets:**
  - `MAX_DEPTH` 256
  - `MAX_POINTS` 1024
  - `MAX_DASHES` 10 000
  - `MAX_POINTS_PER_ARTBOARD` 2 000 000
  - `MAX_LAYER_DEPTH` 32
  - image side 4096
  - event cap 64 per frame
  - pointer queue 32
  - listener nodes 2^20
  - one transition per layer per advance
  - event name ≤ 1 KiB and payload ≤ 64 KiB
  (ADR-0004/0007)
- **Animation:** uint, enum, bool and string properties are not animatable, and there is no reverse play. (ADR-0004)
- **Reference renderer differences** are handled by documented tolerance overrides. (ADR-0004)
- **Format evolution:**
  - `since` versions a whole entry.
  - Old readers cannot skip unknown enum values.
  - Binary is not self-describing; use `vbie convert`.
  (ADR-0003)
- **Draw lists are deltas after the first draw**, and the WASM view is valid only until the next call. (ADR-0005/0006)
- **Inputs and pointer:**
  - Duplicate input names: the first one wins.
  - Paused players drop pointer input except leave.
  - Only the primary pointer and main button are forwarded.
  - A listener error is isolated.
  - A lenient state-machine build disables invalid items.
  (ADR-0007)
- **Editor:** one artboard; `keyed` cannot nest; history is capped at 200 steps; `render_frame` is capped at 4096²; copy does not copy keyframes; ungroup drops group opacity and clip. (ADR-0006)
