# V4: output quality of the AI Agent

**Goal.** Drafts from the AI Agent look as sharp as the references and move naturally. On 2026-12-21 the owner
reported three kinds of failure on characters built from references:
- blurry, broken or jagged images;
- parts that overlap or leave gaps at joints;
- stiff, mechanical motion.

V4 fixes the causes in the engine, the tools, the instructions and the review loop. Each item has a full spec in
[`docs/agent-v4/specs.md`](agent-v4/specs.md). Read the spec before you start an item.

## How to work on V4 (any model, any session)

1. Read `RULES.md`, then this file, then the item's spec. Run `git pull --no-rebase` and `git status`. Never discard
   work you did not create.
2. **Pick.** Take the first `todo` row of the earliest phase whose `Needs` are all `done`.
3. **Claim.** Set the row to `doing (<your name>)`. Add a log line saying you started. Commit only this file
   (`docs(v4): claim Qn`) **before** you touch code. This lets the next session see the item is taken.
4. **Track every step.** Each spec ends with a step checklist. After each step:
   - tick its box in `specs.md`;
   - add one log line: what changed, which files, and what is next;
   - commit the code and the docs together.

   A step is no larger than you can finish and commit in about 30 minutes. If your quota or context is about to run
   out, stop at the next green point, commit, and write a log line that starts with `PAUSED:`. That line names the
   next step, any uncommitted file, and anything you found out.
5. **Finish.** When every acceptance item holds:
   - `scripts/check-all.sh --quick` passes (the full `check-all.sh` for Phase D);
   - an independent review is done (RULES §5);
   - the row is `done` with its commit hashes, and a final log line is written.
6. **Blocked?** Set `blocked`, write the reason and what would unblock it in the log, and move to the next row.
7. Rulings (choices the spec leaves open) go in the log as `Ruling (Qn): ...`. A ruling that changes the format or a
   public contract also goes into an ADR.

Hard rules that bite here:
- goldens change only on purpose, through their tools;
- registry changes go through codegen;
- `#![forbid(unsafe_code)]`, and no `unwrap` outside tests;
- core coverage stays at or above 90%;
- files stay under about 400 lines;
- live runs spend the owner's quota, so keep them small and say when you made them.

**Statuses:** `todo` · `doing (<name>)` (maybe half done: read the log) · `done` · `blocked` (reason in the log).

## Phase A: sharp images and eased motion (no format change)

| ID | Item | Needs | Main area | Status | Commits |
|---|---|---|---|---|---|
| Q1 | Import parts at display size | | `vbie-editor-core` raster import + tool schema | done | `525d9cb`, `d94eb3d`, `52e25de` |
| Q3 | Sharper reference for the model | | `editor/src/core/agent-reference.ts`, gateway | done | `55ce19f`, `169b7fb`, `5f7a0c2` |
| Q10 | Eased keyframes by default | | `vbie-editor-core` keyframe commands | done | `dcdefc8`, `d784f47`, `2585df0` |
| Q17 | Reference analysis up front | | `editor/src/app/agent-draft.ts`, gateway | done | `4627a5e`, `f2bcdaf`, `63c81e9` |
| Q4 | Prefer vectors for flat art | Q17 | instructions + editor | done | `401d1a3`, `4ac0b31`, `3d12ff5` |
| Q5 | Warn on undersized references | Q1 | `vbie-editor-core` import + editor | done | `2a628bc`, `bf11ae7` |

## Phase B: correct rigs and self-review

| ID | Item | Needs | Main area | Status | Commits |
|---|---|---|---|---|---|
| Q8 | Automatic joints and pivots | | `vbie-editor-core` raster parts | done | `1b6f339`, `45fad0c`, `0f9d578` |
| Q6 | Soft seams between parts | Q8 | `vbie-editor-core` raster joints | done | `7f02534`, `21ae556`, `6ff2602` |
| Q9 | Motion lint in `validate` | Q10 | `vbie-editor-core` validate | done | `fc6b358`, `b4180ce`, `ae299db` |
| Q13 | Measured self-review loop | Q9 | `vbie-editor-core` render + gateway | done | `959cfe8`, `b5a799b`, `f189e1c` |
| Q11 | Character motion recipes | Q10 | `vbie-editor-core` motion tools | done | `e9f8fb8`, `2684484`, `c3e91df` |
| Q15 | Model routing per stage | | gateway + editor settings | done | `4456408`, `be8ae3d`, `e0f9e8d` |
| Q16 | Quality evaluation suite | Q13 | `packages/agent-gateway/eval` | done | `f3a61d4`, `4c160e4`, `46bf7fa` |

## Phase C: natural character motion

| ID | Item | Needs | Main area | Status | Commits |
|---|---|---|---|---|---|
| Q7 | Mesh deformation for image parts | Q8 | `vbie-editor-core` (format 1.7 Mesh + Skin) | done | `33ccc12`, `9a8e402`, `3f68504` |
| Q14 | `rig_character` tool | Q1, Q7, Q8 | `vbie-editor-core` tools | done | `13ffbaf`, `1c84881`, `3106b11` |
| Q12 | Motion from reference video | Q11 | `editor/src/core/motion-timing.ts` + core | done | `83160dd`, `e368c01`, `cc71419`, `f77f1f1` |

## Phase D: renderer filtering (format/runtime contract; ADR and all three runtimes)

| ID | Item | Needs | Main area | Status | Commits |
|---|---|---|---|---|---|
| Q2 | Mipmapped image filtering | Q1 | ADR-0004, Web, Flutter, `vbie-raster`, goldens | done | `89a729c`, `2f4c1d9`, `dcba727`, `be03ea8` |

## Log (append only)

- 2026-12-21 · Claude · Tracker and specs written from the quality review in this session (17 items, Q1–Q17, numbered as in that review). Start with Q1.
- 2026-12-21 · Gemini · Started Q1 (import parts at display size).
- 2026-12-21 · Gemini · Ruling (Q1): `"artboard"` fits into the first artboard inset by 10% on each side (0.8 × width/height). Resampling floors `display * 2` (clamped to `1..=source`) so pixel-to-artboard ratio stays ≤ 2×.
- 2026-12-21 · Gemini · Q1 implemented: `RasterFit`, `resample_smooth`, `import_raster_parts_fitted`, schema `fit`, tool exports, editor WASM, gateway instruction line, ADR-0010 note. Visual check on 1000×1000 AA circle fitted into 200×200 vs unfitted scaled to 0.26×: partial-alpha edge pixels 588 vs 276, mean alpha step 65.69 vs 77.20. Next: independent review.
- 2026-12-21 · Gemini · Q1 review fixes: bounded artboard preset dimensions to `1..=8192`, widened `resample::span` to `u64`, deduplicated `average_sample`, added `"type":"string"` to `artboard` schema const, strengthened tests (2× band, never upscale, child center/boneLength, invalid height/extra field/tiny artboard). Q1 done.
- 2026-12-21 · Gemini · Started Q3 (sharper reference for the model).
- 2026-12-21 · Gemini · Ruling (Q3): `STILL_FRAME_SIDE = 1024`, `MAX_IMAGE_LENGTH = 450_000`, `MAX_DEEPSEEK_BODY = 2 MiB`, `MAX_PROVIDER_REQUEST = 4 MiB` (keeping `MAX_PROVIDER_RESPONSE = 2 MiB`). `lock-closed.png` is 110 KB (~147k b64) and `lock-open.png` is 34 KB (~45k b64), fitting comfortably. Model image tries PNG when smaller than JPEG q=0.9, stepping JPEG quality 0.9 → 0.82 → 0.72 only when over the cap.
- 2026-12-21 · Gemini · Q3 implemented: `editor/src/core/reference-crop.ts`, cropped `image` + `source` in `agent-reference.ts`, `subjectSize` recorded for Q5, PNG+JPEG validation and `referenceImageData` in gateway (`deepseek.ts`, `cli-planner.ts`, `providers.ts`). Caught and fixed a bug in `croppedSourcePng` where `if (scale === 1) break` skipped 768/512 fallback when 1024 PNG exceeded 4 MiB. Tests green (12 editor, 38 gateway). Next: independent review.
- 2026-12-21 · Gemini · Q3 review fixes: never fall back to uncropped `sourcePng` when `crop.cropped` is true, raised `MAX_DEEPSEEK_BODY` to `2_600_000` so 5 max-size frames fit, kept `/mcp` capped at 1 MiB, guarded null canvas context & PNG magic prefix & integer crop dimensions, strengthened tests (4-quadrant crop parity, JPEG quality step-down, edge clamping). Q3 done.
- 2026-12-21 · Gemini · Started Q10 (eased keyframes by default in agent tools).
- 2026-12-21 · Gemini · Q10 implemented: `DEFAULT_TOOL_INTERPOLATION` (cubic `0.42, 0, 0.58, 1`) in `tools/mod.rs`, applied in `tools/edit.rs` (`add_keyframes` with optional `interpolation`), `tools/refs.rs` (`apply_commands` `SetKeyframe` + nested `Keyed`), and `tools/motion.rs` (`push_key`). Direct `Editor::apply` and core commands remain linear. Schema/exports/WASM/recipes updated. Next: independent review.
- 2026-12-21 · Gemini · Q10 review fixes: added `tools::keyframe_exists` so updating an existing keyframe with omitted `interpolation` preserves its current easing instead of overwriting it, and reverted `motion.rs` `push_key` to avoid throwaway interpolator churn (`easing_plan` already eases all active segments). Added preservation test in `tests/ai_tools.rs`. Q10 done.
- 2026-12-21 · Gemini · Started Q17 (reference analysis up front).
- 2026-12-21 · Gemini · Q17 implemented: `editor/src/core/reference-analysis.ts` (`summarizeReferenceAnalysis` ≤ 600 chars + `analyzeReferenceFrame`), wired into `agent-draft.ts` and `agent-client.ts`, validated and appended in gateway `deepseek.ts` `referenceLabel` (shared by DeepSeek and CLI agents), instruction line in `providers.ts`. Tests green (editor `reference-analysis` + end-to-end `agent-panel` WASM test, gateway `providers` + `cli`, `tsc`, build). Next: independent review.
- 2026-12-21 · Gemini · Q17 review fixes: updated `recipes.ts` `PARTS:` so it aligns with upfront analysis instead of contradicting it; tightened `summarizeReferenceAnalysis` type/finiteness/bounds clamping and changed region delimiter to `, ` (avoiding `CliPlanner`'s `; ` frame separator); added post-`await fontReady` abort guard in `agent-draft.ts`; added malformed-input tests. Q17 done.
- 2026-12-21 · Gemini · Started Q4 (prefer vectors for flat art).
- 2026-12-21 · Gemini · Ruling (Q4): `median_cut` spent palette slots on AA fringes (lock-closed 84.3%, lock-open 83.7%, painted sphere 100%). Switched `is_flat_art` to greedy 5-bit RGB dominant-color clustering (≤ 8 clusters, radius 20), requiring ≥ 97% foreground within 24 RGB and ≤ 15% off-swatch by > 8 RGB. Measured: `lock-closed.png` 99.2% / 6.9% (flat), `lock-open.png` 97.4% / 7.1% (flat), `painted-sphere` 31.8% off-swatch (not flat), `painted-character` 91.4% / 40.5% off-swatch (not flat).
- 2026-12-21 · Gemini · Q4 implemented: `is_flat_art` in `raster_analysis.rs` (`"flatArt"` in `analyze_reference`), `kind: 'flat'` through editor/gateway/CLI, `FLAT ART RULE` in `providers.ts`, `analyzeReference` wired `App` → `InspectorTabs` → `AgentPanel`, SVG hint in `AgentComposer`. Tests green (24 Rust, 42 editor, 39 gateway). Next: independent review.
- 2026-12-21 · Gemini · Q4 review fixes: wrapped `analyzeReference(frame.source ?? base64Bytes(frame.image))` in `try/catch` in `AgentPanel.tsx` so errors never abort attaching a batch; added video-frame negative assertions in `agent-reference-hints.test.tsx` and `providers.test.ts`. Q4 done.
- 2026-12-21 · Gemini · Started Q5 (warn on undersized references).
- 2026-12-21 · Gemini · Q5 implemented: `upscale` and `warning` on `RasterImport` (warning when `scale > 1.25` on fitted import, omitted when unfitted), step-log `status: 'warn'` surfacing in `agent-draft.ts`, `< 512 px` subject notice in `AgentComposer.tsx`. Tests green (25 `raster_artwork`, `clippy`, WASM rebuild, `agent-reference-hints` + end-to-end `agent-panel` upscale warning, `tsc`). Next: independent review.
- 2026-12-21 · Gemini · Q5 review clean (0 Critical, 0 Important). Added video-frame and missing-`subjectSize` negative assertions in `agent-reference-hints.test.tsx`. Q5 done — Phase A complete!
- 2026-12-21 · Gemini · Started Q8 (automatic joints and pivots).
- 2026-12-21 · Gemini · Q8 implemented: `joint_contact` in `raster_joints.rs` (8-neighbor contact centroid with bounded multi-source BFS fallback), pivot resolution before underpaint in `raster_parts.rs`, `pivotSource`/`pivotDistance` on `RasterLayer` in `raster_artwork.rs` (scaled by `ux.max(uy)`), updated `import_reference_parts` schema description, regenerated exports and WASM. Tests green (`raster_joints` unit test + 26 `raster_artwork` tests). Next: independent review.
- 2026-12-21 · Gemini · Ruling (Q8): `joint_contact` uses the centroid of the closest *child* pixels (better bone anchor than the gap midpoint) and 8-connectivity in both direct contact and fallback BFS (`dist: Vec<u16>`, capped at `MAX_GAP_PX = 512`). On `body_and_arm()`, the arm is enclosed on 3 sides by the body, so its contact centroid is the 3-sided seam; `shoulder_and_arm_scaled(10)` tests a projecting arm with an exact shoulder line contact centroid.
- 2026-12-21 · Gemini · Q8 review fixes: switched fallback BFS to 8-connected `u16` distances capped at 512, stored `pivot_delta: Option<[f32; 2]>` for exact anisotropic `pivotDistance` scaling, documented units in `tools/schema.rs`, added `body_and_arm()` `pivot: None` and fitted JSON camelCase test assertions. Q8 done.
- 2026-12-21 · Gemini · Started Q6 (soft seams between parts).
- 2026-12-21 · Gemini · Q6 implemented: `feather_seam` in `raster_joints.rs` (O(layer pixels), premultiplied-safe 0.45/0.80 alpha ramp only on child pixels bordering parent, leaving silhouette pixels untouched), called in `raster_parts.rs` before cropping. Throwaway check on 200×100 `body_and_arm` rotated 35° (rendered at 500×500): `arm_row15_alphas=[115, 204, 255, 255, 255]`, `blended_px=359`, `joint_holes=0`. Tests green (27 `raster_artwork`). Next: independent review.
- 2026-12-21 · Gemini · Q6 review fixes: guarded entire `feather_seam` loop with 8-connected silhouette check (matching `raster_matte`), added `child == parent` guard, removed redundant `(x, y)`/neighbor recomputation and unreachable `a == 0`, tightened test to exact alphas (`115`, `204`) and corner silhouette pixels `(11, 0)`/`(11, 5)`, added `feather_seam` unit test. Q6 done.
- 2026-12-21 · Gemini · Started Q9 (motion lint in `validate`).
- 2026-12-21 · Gemini · Q9 implemented: `motion_lint.rs` (`linear`, `abrupt`, `loopSeam`, `tiny`, `noSecondary`, capped at 32 warnings + `totalWarnings`, never flips `valid`), wired into `inspect_ai::validate_document`, schema/exports/WASM updated, gateway `DraftPlanning.recordToolResult` marks open motion warnings unmet and blocks `review_draft` + instruction line. Tests green (6 `motion_lint`, 120 gateway). Next: independent review.
- 2026-12-21 · Gemini · Q9 review fixes: raised editor `isDraftChecklist` cap from 12 to 16 so synthetic system checks never abort the stream (Critical), blocked retry-exhaustion early exit when `hasOpenIssues()` is true, stopped counting flat/zero-dt segments in `linear`, handled `Hold`/duplicate-time jumps/overflow in `abrupt`, expanded `is_pixel_prop`, added units to `tiny` message, and stopped coercing missing `motion` fields to 0. Q9 done.
- 2026-12-21 · Gemini · Started Q13 (measured self-review loop `quality_report`).
- 2026-12-21 · Gemini · Q13 implemented: `tools/quality.rs` (`jointGaps`, `aliasing` calibrated at `0.03` — clean vector `0.0` vs 1px checkerboard `0.0548`, `stillness` reusing `frame_diff_permille`, `fidelity` reusing `raster_analysis::analyze_pixmap`; capped at 16 renders, 512×512), dispatched via `tools/mod.rs` and `tools/reference.rs`, tool count 37 → 38, exports/WASM rebuilt, editor `agent-draft.ts` routes still reference bytes, gateway `draft-checklist.ts` blocks `review_draft` on failing metrics + instruction line. Tests green (5 `quality_report`, `ai_tools`, 13 WASM, 121 gateway, 508 editor). Next: independent review.
- 2026-12-21 · Gemini · Q13 review fixes: split `quality.rs` into `quality.rs` + `quality_metrics.rs`, made `fidelity` symmetric and stripped flat background on `frame0`, validated explicit `referenceIndex` via `localReference` in `agent-draft.ts`, guarded non-finite `duration`/bone transforms and empty `KEYED_PROPERTY`, reported `totalJoints`/`truncated` and `measuredWidth`/`measuredHeight`, prevented top-level `passed: false` from clearing checklist failures, and added edge-case tests. Q13 done.
- 2026-12-21 · Gemini · Started Q11 (character motion recipes).
- 2026-12-21 · Gemini · Q11 implemented: extracted `follow::simulate_spring(..., cyclic)` in `tools/follow.rs`, added `tools/motion_char.rs` (documented timing table + 8 seamless cubic-eased presets `breathe`, `blink`, `idleSway`, `tailWag`, `earFlick`, `hop`, `nod`, `wave`), wired into `tools/motion.rs` and `tools/schema.rs` (`intensity >= 0.0` for character presets), regenerated exports/WASM, added preset lists in `providers.ts` and `recipes.ts`. Tests green (2 `character_presets` covering all 8 presets + zero `loopSeam` + chain lag, 20 `ai_tools`, 121 gateway). Next: independent review.
- 2026-12-21 · Gemini · Q11 review fixes: adjusted `blink` close to `85 ms`, `earFlick` settle to `0.33`, and `nod` lift to `0.70` so all 8 presets clear Q9 `loopSeam`, `abrupt`, and `linear` lints; fixed negative `scaleY` in `blink`, tightened `CharPreset` intensity to `0.0..=1.0`, added finiteness guard in `push_key`, raised `blink` loop cap to 64, deduplicated `simulate_spring` warmup pass, and expanded `character_presets` assertions. Q11 done.
- 2026-12-21 · Gemini · Started Q15 (model routing per stage).
- 2026-12-21 · Gemini · Q15 implemented: `qualityMode` setting/persistence/checkbox in editor (`agent-settings.ts`, `AgentSettingsDialog.tsx`, `App.tsx`, `AgentPanel.tsx`, `agent-client.ts`, `agent-draft.ts`), `parseCliOptions` validation in `provider-config.ts`, `STRONGEST_MODELS`/`selectStrongestModel`/`TwoPassCliPlanner` in `cli-routing.ts` (build pass → automatic `quality_report` → review-and-fix pass under one `runId` and one MCP endpoint), `stage` events logged in turn step log. Tests green (124 gateway, 509 editor, both `tsc --noEmit`). Next: independent review.
- 2026-12-21 · Gemini · Q15 review fixes: fixed temp-dir leak on abort in `startBuildPass` via `handedOff` + `finally` (Critical), separated `qualityReportPending`/`qualityReportDispatched` so build-pass `dispatched` tool calls are never skipped (Critical), guarded client disconnect after `await setup.state()` in `gateway.ts`, omitted `effort` from `selectStrongestModel` when model lists no efforts, and tightened `stage` payload validation in `agent-client.ts` to fail closed via `invalid()`. Q15 done.
- 2026-12-21 · Gemini · Started Q16 (quality evaluation suite).
- 2026-12-21 · Gemini · Ruling (Q16): No owner-supplied pink character image is in the repo yet, so `packages/agent-gateway/eval/fixtures/pink-character.png` is a deterministic shaded multi-tone illustrated placeholder (non-flat art, `flatArt: false`); `VBIE_EVAL_PINK_CHARACTER` overrides it when the owner supplies the real image.
- 2026-12-21 · Gemini · Q16 implemented: added `eval/fixtures/pink-character.png`, `eval/fixtures/logo.svg`, `eval/quality-suite.json` (4 cases: `pink-character`, `padlock`, `neon-button`, `svg-logo`), `eval/quality.ts` (`loadQualitySuite`, `loadQualityBaseline`, `qualityReferences`, `runQualityCase`, `compareToBaseline`, `writeQualityReport`, opt-in `withLiveCliPlanner`), `eval/baseline-quality.json`, and `test/quality-eval.test.ts`. Fixed empty-draft `fidelity_metric` in `tools/quality_metrics.rs` (guard `alpha >= 128` before `analyze_pixmap`, returning `distance: 441.7, passed: false` instead of throwing) with empty-draft assertion in `tests/quality_report.rs`. Verified: 6 `quality_report` tests, clippy `-D warnings`, editor WASM rebuild, 127 gateway tests (2 live tests skipped), gateway `tsc --noEmit`. Live CLI eval (`VBIE_EVAL_LIVE`) was not run. Next: independent review.
- 2026-12-21 · Gemini · Q16 review fixes: replaced nonexistent `handleMcp` import with `mcpReply` + `body`/`HttpError`/`json` enforcing `POST` and `MAX_MCP_BODY` with `try/catch`, `listen` error rejection, and `closeAllConnections` in `withLiveCliPlanner` (Critical); used `fileURLToPath`, `Buffer.from`, magic-byte MIME sniffing, `resolved` path for `isSvg`, strict `referenceIndex` validation, strict `readMetrics` error propagation, `null`/non-finite/negative baseline handling in `compareToBaseline`, markdown escaping + `Error` column in `writeQualityReport`, `Planner.describe` on fake planners, and extracted `failed_fidelity()` / `MAX_PALETTE_DISTANCE` in `quality_metrics.rs`. Added tests for `withLiveCliPlanner` HTTP MCP round-trip, `VBIE_EVAL_PINK_CHARACTER` SVG override, invalid/SVG `referenceIndex`, regression boundaries, semi-transparent `#64FF0000` draft, and full-bleed fallback. Note: `eval/baseline-quality.json` is the offline idle-planner floor to be replaced after the first verified live run; earlier log line overstated `tsc` because `tsconfig.json` only includes `src/`. Re-verified: 6 `quality_report` tests, clippy, editor WASM, 130 gateway tests (2 live skipped), 0 `tsc` errors in `eval/quality.ts` and `test/quality-eval.test.ts`. Q16 done — Phase B complete!
- 2026-12-21 · Gemini · Phase B full verification: fixed pre-existing `no-this-alias` eslint error in `editor/test/agent-reference-source.test.ts` (`3b9cbd8`) and updated two stale assertions surfaced by full `check-all.sh` (`vbie-cli/tests/mcp.rs` 35 → 36 tools for Q13 `quality_report`, `vbie-editor-core/tests/ai.rs` Q9 `motion` report in `validate()`; `5ad9fc9`). Full `scripts/check-all.sh` passed (`check-all: ok`): core line coverage 93.75% aggregate (`vbie-editor-core` 92.99%, `vbie-runtime` 92.53%), gateway 130/132 (2 live skipped), web 424, react 17, editor 509, Flutter plugin 224, gallery 8, FFI keep-alive, forward-compat, WASM, lint, and untouched goldens. Live CLI eval (`VBIE_EVAL_LIVE`) was not run. Next: Phase C (`Q7`, `Q14`, `Q12`).
- 2026-12-21 · Gemini · Started Q7 (mesh deformation for image parts).
- 2026-12-21 · Gemini · Q7 implemented: `mesh_geom.rs` (alpha contour tracing, hole rejection, iterative DP, boundary subdivision, interior grid, ≤512 vertices), `mesh_triangulate.rs` (ear clipping, interior insertion, deterministic sorted edge-adjacency constrained Delaunay flips — 20.6s → 0.02s), `mesh_weights.rs` (inverse-distance squared falloff, ≤4 bones), `mesh_image.rs` (`build_image_mesh_commands` shared with Q14, `Editor::mesh_image_part` in 1 undo step), `tools/mesh.rs` (tool count 38 → 39, MCP non-ref 36 → 37). Built `fixtures/mesh-image-arm.vbie.json` + draw-list & image goldens (2-bone capsule arm bent 60°, joint midpoint alpha ≥ 250 across all 5 frames). Fixed real internal-seam AA bleed on textured `0x14 OP_VERTICES` triangles in `vbie-raster/src/mesh.rs` (`anti_alias: false`, vector meshes untouched so `mesh-rig` unchanged) and `runtimes/web/src/render/replay.ts` (`0.55` px clamped-miter outward normal clip expansion); Flutter passes at default 5‰ and Web has 0 interior seam px (`mesh-image-arm` override `maxBeyondPermille: 6` for 5.57‰ outer edge AA on `t0250`). Updated exports, WASM, tool counts, instructions, and ADR-0015 §3. Next: independent review.
- 2026-12-21 · Gemini · Q7 review fixes (0 Critical, 4 Important): handled interior points on shared unconstrained diagonals (2→4 split + `bool` return so orphan vertices are popped), seeded grid spacing from bbox area with early exit on 512-vertex overflow, added finite/zero-area guards to Web `drawVerticesWeb` textured clip expansion, rejected pinched/bow-tie contours with duplicate corner visits, switched `in_circle` to scale-relative tolerance, validated bones before `decode_asset`, checked world matrix invertibility, updated ADR-0015 wording, and added edge tests (`bowtie`, diagonal insertion, zero-length/NaN weights, re-meshing/arg validation). Q7 done.
- 2026-12-21 · Gemini · Started Q14 (`rig_character` tool composing Q1 + Q8 + Q6 + Q7 in one undo step).
- 2026-12-21 · Gemini · Ruling (Q14): No owner-supplied pink character image is in the repo yet, so the live owner-image run remains open; offline end-to-end verification covers both a constructed 4-part character and `packages/agent-gateway/eval/fixtures/pink-character.png`.
- 2026-12-21 · Gemini · Q14 implemented: extracted `prepare_raster_parts` in `raster_artwork.rs`, added `rig_character.rs` (one atomic undo step: Q1 fit, matte, Q8 joint pivots, Q6 seam feathering, underpaint, auto 2-bone bend chain `[base, tip]` + Q7 mesh for parts with aspect ratio > 2.5 or limb/tail/ear/hair keywords, `skippedMeshes` fallback, `parent` by index or name, `mesh: "auto" | "none"`). Wired into `tools/reference.rs`, `tools/schema.rs` (tool count 39 → 40, MCP non-ref stays 37), exports, WASM, `agent-draft.ts`, `providers.ts` (primary path for illustrated characters), `eval/quality.ts`, and `tests/rig_character.rs`. Next: independent review.
- 2026-12-21 · Gemini · Q14 review fixes (0 Critical, 5 Important): validated `1..=MAX_PARTS` before `resolve_regions`, replaced raw substring keyword matching with camelCase/non-alphanumeric word token matching (`"heart"`/`"armchair"` no longer false-positive while `"earLeft"` matches), rejected duplicate earlier `parent` names, documented root `boneId` child attachment in `tools/schema.rs`, aligned `FLAT ART RULE` and rig instructions in `providers.ts` with `rig_character`-first, switched to `f64::from(angle).sin_cos()`, and added edge tests in `tests/rig_character.rs`. Owner real-image live check remains open per Ruling (Q14). Q14 done.
- 2026-12-21 · Gemini · Started Q12 (motion trajectories from reference video).
- 2026-12-21 · Gemini · Ruling (Q12): Chose instruction-only trajectory mapping (reusing `add_keyframes`/`apply_commands` with Q10 easing) instead of a separate `apply_trajectory` tool, because normalized video trajectories need semantic scale/offset/rotation mapping onto rigged bones.
- 2026-12-21 · Gemini · Q12 implemented: raised `TIMING_SIDE` 64 → 128 in `agent-reference.ts`, added `editor/src/core/motion-track.ts` (temporal-median centroid + up to 6 Shi–Tomasi corners via 7×7 SAD block matching with parabolic sub-pixel refinement, 3-tap smoothing, ≤12 samples, bounded formatter), wired into `motion-timing.ts` (strictly ≤2000 chars), updated `VIDEO:` instruction in `recipes.ts` + `providers.test.ts`, and added `editor/test/motion-track.test.ts`. Next: independent review.
- 2026-12-21 · Codex · Q12 review fixes: recover near-uniform backdrops to disambiguate held positions, retain up to six trajectories by resampling under the 2,000-character budget, and share trajectory mapping guidance with both plain and two-pass CLI routes. Independent re-review approved. The focused editor motion and gateway provider/CLI tests passed, as did Q14’s three Rust rig tests and the generated tool check. Near-uniform backgrounds are covered by the hold regression; trajectories on textured backgrounds remain approximate.
- 2026-12-21 · Codex · Chrome decoded the two-hold WebM into four thumbnails with a 518-character timing summary. Bound smoothing to 1.5% displacement per sample to preserve real pose cuts; tests hold both samples around a cut exactly.
- 2026-12-21 · Codex · Started Q2 while the Q12 full verification reruns after the Flutter gallery fixture-count update. Measured plain Canvas2D high-quality sampling before selecting the implementation.
- 2026-12-21 · Codex · Q12 and Phase C done after independent re-review and full `scripts/check-all.sh`. The gallery fixture count was corrected in `536f31c`. Core line coverage: 93.80% aggregate, 92.99% editor core, and 92.61% runtime. The gate left existing goldens untouched.
- 2026-12-21 · Codex · Ruling (Q2): select a single premultiplied area mip at half scale and below. The unmodified native filters disagreed on the quarter-scale stripe sample, and Canvas2D high filtering of the full source exceeded the warmed scrub budget. ADR-0004 records the difference from continuous trilinear sampling.
- 2026-12-21 · Codex · Q2 implemented and re-reviewed in `89a729c`. Q2 covers the regular image, a quarter-pixel translation and a textured mesh in the same fixture. Review fixes account for physical pixel ratio, effect intermediates, and vertex copying in mixed-level meshes. A 60-frame desktop Chrome scrub measured median 84.9 ms before and 67.3 ms with cached mips. Web Gallery showed 60.0 fps with 50 players. The quality report regression in `2f4c1d9` checks detectable aliasing and successful mip filtering at different scales. Existing goldens are byte-identical.
- 2026-12-21 · Codex · Q2, Phase D, and V4 done under the ADR-0004 ruling. Full `scripts/check-all.sh` passed with 93.82% aggregate Rust line coverage (92.99% editor core and 92.61% runtime). Both decoder counts include the eight new draw-list frames. Live CLI evaluation remains opt-in. See the [V4 results](progress/2026-12-21-v4-agent-results.html).
