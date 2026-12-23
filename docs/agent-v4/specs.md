# V4 item specs

Tracker and workflow: [`docs/AGENT-V4.md`](../AGENT-V4.md). Each spec gives the problem, today's code, the design,
acceptance (all must hold) and a step checklist. Tick a step's box in the same commit as its code, then add a log line
in the tracker. Paths are relative to the repo root.

Shared facts:
- Reference parts import: `core/crates/vbie-editor-core/src/raster_artwork.rs` (`import_raster_parts`,
  `part_commands`), `raster_parts.rs` (`outlined`, `components`, `foreground`), `raster_joints.rs` (ownership,
  underpaint) and `raster_matte.rs` (soft rim). Tool schemas live in `src/tools/schema.rs`; the reference tools are
  in `src/tools/reference.rs`.
- After a schema change, run `scripts/export-agent-tools.sh` (it writes
  `packages/agent-gateway/src/core-tools.generated.ts`) and `scripts/build-editor-wasm.sh`. The WASM test
  `core/crates/vbie-editor-wasm/src/lib.rs` and `editor/test/ai-tools.test.ts` count the tools.
- The agent instructions are `DEEPSEEK_INSTRUCTIONS` and `DRAFT_REVIEW_INSTRUCTIONS` in
  `packages/agent-gateway/src/providers.ts`, plus `recipes.ts`. The CLI agents get the same text (ADR-0018).
- Browser-side reference preparation is `editor/src/core/agent-reference.ts`. Each frame has:
  - `image`: the model's 512 px JPEG;
  - `source`: a lossless PNG of up to 1024 px for the reference tools;
  - `vector`: an SVG file's text.
  The draft runner is `editor/src/app/agent-draft.ts`.
- Runtime image sampling is bilinear, clamp-to-edge, without mipmaps (ADR-0004). Imports must not rely on the
  runtime to downscale well until Q2 lands.
- Measure, don't assume. For image work, render with `Editor::render_frame` / `render_strip` in a throwaway test, look
  at the PNGs, and delete the test before committing (see the V4 log for examples).

---

## Q1 · Import parts at display size

**Problem.** `import_reference_parts` stores each part at source resolution (up to 768 px wide) and gives the Image
that pixel size. The agent then scales the group down to fit the artboard, often to 0.3–0.5. Bilinear sampling
without mipmaps aliases above a 2:1 reduction, which shows as jagged, shimmering edges in motion.

**Design.**
- Add an optional `fit` argument: `{ "width": w, "height": h }` (artboard units, the box the character should occupy)
  or `"artboard"` (the first artboard inset by 10%).
- The importer computes `scale = min(w / srcW, h / srcH)` and resamples the whole cut-out once with
  `fit_raster_smooth` at `scale × 2` (2× for retina; never above source size). It then slices the parts from the
  resampled image and places Images and pivots in artboard units, so the group's scale stays 1.
- Without `fit`, keep today's behavior (no surprise for old calls).
- Update the tool description and the instructions: "always pass fit; never scale the imported group below 0.5".

**Acceptance.**
- With `fit`, every part's pixel size is at most 2× its size on the artboard (test asserts the ratio for a
  1000 px source fitted into 200×200).
- Pivots and centers land at the same normalized spots as before (test compares to the unfitted import).
- Undo is still one step, and the asset budget is still enforced.
- A visual check (throwaway test) of a fitted import rendered at 1× shows no stair-stepping on curved edges.

**Steps.**
- [x] Failing tests in `tests/raster_artwork.rs`: the size ratio, the pivot positions, and no `fit` means unchanged.
- [x] Resample before slicing; scale centers and pivots; set Image `width`/`height` in artboard units.
- [x] Add the schema `fit`; regenerate the tool exports; rebuild the WASM; update the tool-count tests if needed.
- [x] Add the instruction line, plus the gateway test that asserts it is present.
- [x] Visual check; ADR-0010 note; tracker done.

## Q2 · Mipmapped image filtering (Phase D)

**Problem.** Even with Q1, scaled or rotated images and zoomed-out views alias, because every runtime samples
bilinear without mipmaps (ADR-0004).

**Design.**
- Use a cached premultiplied mip level at half scale and below. The original continuous trilinear
  proposal is superseded by the one-level selection ruling in ADR-0004.
- Web: high smoothing preference for both minification paths, using cached half steps.
- Flutter: `FilterQuality.medium` while the selected mip is generated. Choose the level in physical pixels for
  ordinary images and textured triangles.
- `vbie-raster`: build a reference mip chain and sample the selected level bilinearly.
- Write the ADR first. Expect image goldens to change, and update them only through their tools.

**Acceptance.**
- An ADR-0004 amendment (or a new ADR) states the new sampling rule and why.
- The three runtimes and the reference renderer agree within the documented tolerance on a new downscale fixture
  (an image drawn at 25%).
- `scripts/check-all.sh` (full) passes. Every golden change is explained in the log.
- Performance: a 60-frame scrub benchmark stays within 10% (`core/crates/vbie-editor-core/tests/scrub_bench.rs`
  pattern; Web via the gallery perf HUD).

**Steps.**
- [x] ADR draft with the measured before and after on the new fixture.
- [x] Web change and test (`runtimes/web/test/replay.test.ts` expects `'low'` today).
- [x] Flutter change and test (`runtimes/flutter/test/replay_painter_test.dart` expects `FilterQuality.low`).
- [x] `vbie-raster` change, then regenerate the image goldens on purpose.
- [x] Full check-all; review; tracker done.

## Q3 · Sharper reference for the model

**Problem.** The model sees each reference as a 512 px JPEG at quality 0.78. It draws part outlines and pivots from
that, so small features (eyes, fingers, the tail's base) land a few pixels off. That causes overlap and joint errors.

**Design.**
- Crop to the subject first: use the bounding box of non-background pixels plus 6% padding. Then encode at up to
  1024 px, as JPEG at quality 0.9, or as PNG when that is smaller.
- Keep the gateway's per-image limit. Raise `MAX_IMAGE_LENGTH`, and the gateway's `validReferenceFrames` limit
  (180,000 chars), only as far as measured payloads need. Keep a total-body limit.
- The model's normalized coordinates must still map to the tools' source image, so crop that one identically. Simplest
  is to crop the `source` PNG to the same box, so normalized coordinates stay shared.

**Acceptance.**
- A 2000×2000 reference with a 600 px subject yields a model image where the subject spans at least 85% of the
  longer side.
- `source` covers the same normalized box (test: one pixel's color at a normalized point matches in both).
- The gateway accepts the larger frames, and the limits are tested.

**Steps.**
- [x] Crop-box helper with a unit test, using the same background rule as the core's `flat_background`.
- [x] Apply it to `image` and `source`; adjust the limits in the editor and the gateway.
- [x] Tests (`editor/test/agent-reference-source.test.ts`, gateway `providers.test.ts`).
- [x] Tracker done.

## Q4 · Prefer vectors for flat art

**Problem.** Flat icons and logos imported as raster parts blur when scaled. `trace_reference` already makes clean
curves (B1), but the model does not always choose it.

**Design.**
- Using the Q17 analysis, label a reference as "flat art" when it has at most 8 dominant colors covering at least
  97% of pixels and a low share of anti-aliased pixels. Put that label in the reference label, for example:
  `Reference image (index 0, flat art: prefer trace_reference)`.
- Add an instruction rule: flat art goes through `trace_reference`, and illustrated or photographic art through
  parts.
- In the composer, when the user attaches a PNG or JPEG that looks like flat art, show a hint: "Have the SVG? Attach
  it for a sharp result."

**Acceptance.**
- The flat-art classification is tested on the padlock PNGs (`docs/agent-v3/lock-*.png`, which are flat) and on a
  painted character (not flat; use a test fixture image).
- The label appears in the gateway prompt for flat art only.
- The hint shows for flat art only.

**Steps.**
- [x] Classifier in the core (reuse `raster_analysis`), with a test.
- [x] Label through the frame's `format`-like field (`kind: 'flat'`); gateway validation and the label.
- [x] Instruction rule, test, composer hint, test.
- [x] Tracker done.

## Q5 · Warn on undersized references

**Problem.** A 300 px reference shown at 400 px is blurry whatever the pipeline does.

**Design.**
- After a fitted import (Q1), the tool result reports `upscale`, the display size over the source size. When it is
  above 1.25, add `warning: "reference is smaller than its display size; expect blur"`.
- The editor shows that warning in the turn's step log.
- When the user attaches an image whose subject is under 512 px, the composer says so up front.

**Acceptance.**
- The tool result has `upscale` and the warning (tested).
- The composer notice shows for a small image and not for a large one (tested).

**Steps.**
- [x] Core result fields and test.
- [x] Editor notice on attach and in the log; tests.
- [x] Tracker done.

## Q6 · Soft seams between parts

**Problem.** Where a child part meets its parent inside the body, the child's cut edge is hard. Underpaint
(`raster_joints`) fills the gap, but when the child turns, its own edge shows a one-pixel stair.

**Design.**
- Feather the child's edge only where it borders its parent. That edge is a pixel of the child next to a parent-owned
  pixel. Give it a 1–1.5 px alpha ramp.
- Leave the silhouette edge (next to background) to `raster_matte`.
- The underpaint already lies beneath, so the feather shows the parent, not a hole.

**Acceptance.**
- In a test, child pixels next to the parent have alpha in (0, 255). Pixels next to the background are unchanged
  from today.
- A throwaway render of a turned limb shows no visible step at the joint (attach the before and after PNGs to the
  log as a description).

**Steps.**
- [x] Failing test using `tests/raster_artwork.rs` `body_and_arm()`.
- [x] Feather in `raster_joints.rs` after ownership; keep it bounded (O(pixels)).
- [x] Visual check; tracker done.

## Q7 · Mesh deformation for image parts (Phase C)

**Problem.** Parts turn as rigid pieces, so limbs look like a puppet's, and a single rigid joint cannot bend
smoothly. Format 1.7 already deforms Images through `Mesh` (610), `MeshVertex` (611), `MeshTriangle` (612) and
`Skin`/`VertexWeight` (ADR-0015; fixture `fixtures/mesh-rig.vbie.json`). The agent has no tool to build one.

**Design.**
- New tool `mesh_image_part`: `{ imageId, boneIds[], density: "low"|"medium"|"high", falloff? }`.
- Build the mesh:
  1. trace the part's alpha contour;
  2. simplify it (Douglas–Peucker, about 1.5 px);
  3. add interior points on a grid (spacing 24/16/10 px by density);
  4. triangulate with constrained Delaunay inside the contour (write a small bounded ear-clipping plus Delaunay flip,
     or vendor no crate unless it is tiny and already approved);
  5. set UVs from the rest positions.
- Weights: for each vertex, inverse-distance to each bone segment, with smooth falloff across the joint. Normalize,
  and keep at most 4 weights per vertex.
- Limits: at most 512 vertices per part and 4 bones. Every loop is bounded (RULES: untrusted input).
- A command adds the Mesh under the Image as one undo step.

**Acceptance.**
- A scenario test shows that a two-bone arm bent 60° renders continuous, with no gap at the bend. The proof: the
  alpha at the joint's midpoint stays at least 250 across a `render_strip`.
- The vertex and triangle counts obey the limits. Degenerate contours (lines, specks) are refused with a clear
  message.
- Runtime parity: a new fixture `fixtures/mesh-image-arm.vbie.json` with goldens, rendered the same by Web, Flutter
  and `vbie-raster`. Use the existing golden tools.
- Core coverage stays at or above 90%.

**Steps.**
- [x] Contour, simplify and triangulate module with unit tests (convex, concave, with a hole: holes are refused).
- [x] Weights module with tests (one bone gives all 1; two bones give a smooth ramp).
- [x] The tool and its commands, plus a scenario test.
- [x] Fixture and goldens; runtime parity.
- [x] Instructions: when to mesh (limbs, tails, ears, hair), and how to drive the bones.
- [x] Review; ADR-0015 note; tracker done.

## Q8 · Automatic joints and pivots

**Problem.** The model guesses pivot coordinates from a downscaled image, so pivots sit off the joint, and turning
then slides or opens gaps.

**Design.**
- After ownership (`raster_joints::owners`), for each child find its contact region with the parent: the child
  pixels next to parent pixels.
- The pivot is the centroid of that contact region. If there is no contact, use the closest point between the two
  parts.
- Snap the model's pivot to it when within 12% of the child's size. Otherwise keep the model's pivot and report the
  distance in the result.
- Report `pivotSource: "joint" | "model"` per part, so the model learns.

**Acceptance.**
- In `body_and_arm` with the arm pivot given 8 px off, the imported pivot lies within 1 px of the true shoulder
  contact centroid (tested).
- A pivot far from any contact is kept and reported.

**Steps.**
- [x] Contact-region finder with a test.
- [x] Snap and report; update the tool description.
- [x] Tracker done.

## Q9 · Motion lint in `validate`

**Problem.** The model calls `validate`, sees `valid: true`, and stops, even when the motion is mechanical.

**Design.**
- `validate` gains a `motion` report (warnings, never errors) per animation:
  - `linear`: more than half the keyframes of a moving property have linear interpolation;
  - `abrupt`: velocity flips sign inside one segment shorter than 80 ms, or changes more than 4× between neighboring
    segments;
  - `loopSeam`: a loop whose last and first values differ by more than 2% of the property's range;
  - `tiny`: total travel under 2 px or 2° for a property the animation names;
  - `noSecondary`: a character rig (at least 3 bones) whose children never move after their parents;
  - `exitTime` (added 2026-12-23): a transition out of a one-shot with `exitTime` above 1, which usually means it was
    written in seconds instead of as a fraction of the duration.
- Each warning names the object, the property and a one-line fix.
- The instructions say: fix every motion warning before you stop.

**Acceptance.**
- Each warning kind has a test that triggers it and a test that does not.
- The report stays bounded: at most 32 warnings, then a count.
- The gateway draft checklist treats open motion warnings as unmet.

**Steps.**
- [x] Lint module in the core, with one test per rule.
- [x] Wire it into `validate`; update the schema description; regenerate the exports.
- [x] Instruction line and checklist integration in the gateway; tests.
- [x] Tracker done.

## Q10 · Eased keyframes by default

**Problem.** Keyframes the agent adds default to `Interpolation::Linear` (`keyframe.rs`, `command.rs`). Linear motion
is the main cause of the "mechanical" feel.

**Design.**
- In the agent tool paths only (`add_keyframes`, `apply_commands` setKeyframe from tools, `animate_preset` where it
  does not set its own), default to cubic ease-in-out `(0.42, 0, 0.58, 1)` when the call gives no interpolation.
- The editor UI keeps its current default (the user's choice).
- Explicit `linear` still works.

**Acceptance.**
- A tool call without interpolation creates cubic keys (tested).
- The editor's own keyframe creation is unchanged (an existing test stays green).
- The instructions mention the default.

**Steps.**
- [x] Failing test in `tests/ai_tools.rs`.
- [x] Default in the tool layer, not in core commands.
- [x] Instruction line; tracker done.

## Q11 · Character motion recipes

**Problem.** The model invents idle and reaction motion keyframe by keyframe, with uneven timing and amplitude.

**Design.**
- Extend `animate_preset` (`src/tools/motion.rs` / `motion_fx.rs`) with rig-aware presets. Each takes bone or node
  IDs and an `intensity` from 0 to 1:
  - `breathe`: chest/body scale 1 → 1.02, 2.4 s loop, ease-in-out;
  - `blink`: eyes scaleY to 0.1 over 120 ms, every 3–4 s, seeded;
  - `idleSway`: root rotation ±2°, 3 s;
  - `tailWag`: a chain with follow-through delay of 60 ms per segment;
  - `earFlick`;
  - `hop`: anticipation, squash, air time and land;
  - `nod`;
  - `wave`: arm chain with overlap.
- The presets use the default easing from Q10 and `follow_through` for chains.
- Timing constants live in one table, documented with sources (animation principles).

**Acceptance.**
- Each preset creates exact keyframes in a test, the way B2 did.
- Each loops seamlessly: Q9's `loopSeam` stays quiet.
- The instructions list the presets for characters.

**Steps.**
- [x] Table and the first three presets, with tests.
- [x] The remaining presets, with tests.
- [x] Schema, exports, instructions; tracker done.

## Q12 · Motion from reference video (Phase C)

**Problem.** `editor/src/core/motion-timing.ts` extracts only timing bursts from a video ("Video timing (...)"). The
model still guesses each part's trajectory.

**Design.**
- Track a few points across the sampled frames with block matching on the luma samples the editor already takes, at
  up to 128 px. The points are the subject's centroid plus up to 6 strong corners.
- Emit normalized trajectories `{t, x, y}` for each point, smoothed. Add a bounded summary to the frame `timing`
  text: up to 6 points × 12 samples, rounded.
- The model maps the trajectories onto bones (instructions), or a new `apply_trajectory` tool keys a node from one
  trajectory.

**Acceptance.**
- On a synthetic video (a dot moving on a known path), the tracked path is within 3% of the frame size of the truth
  (tested with generated frames).
- The output fits in the existing 2000-character `timing` limit.

**Steps.**
- [x] Point tracker on luma samples, with a test.
- [x] Trajectory summary in the timing text, with a test.
- [x] Optional `apply_trajectory` tool, or an instruction-only mapping. Record the choice as a ruling.
- [x] Tracker done.

## Q13 · Measured self-review loop

**Problem.** The model reviews small preview images by eye and misses gaps, jaggies and stiffness.

**Design.**
- A new tool, `quality_report`, returns numbers instead of only images:
  - `jointGaps`: for each child bone, render the animation at its extreme frames, sample alpha along the joint
    contact, and report the minimum alpha and the frame;
  - `aliasing`: the share of high-frequency edge energy on the strongest edges at 1×. Compare it to the same render
    at 2× downsampled, to get a jagginess score;
  - `stillness`: frames with near-zero difference inside an animation that should move (reuse `verify_motion`);
  - `fidelity`: palette distance between the draft frame at 0 and the reference, if one is attached. This reuses
    `analyze_reference` in the editor because the core has no reference here; the editor tool wrapper passes the
    reference bytes.
- Thresholds go in one table.
- The instructions say: run `quality_report` before `validate`, fix whatever fails, and run it again.

**Acceptance.**
- Each metric is tested on a constructed good case and a bad case (a gap, a jaggy edge, a frozen animation).
- The report stays bounded in size and time: at most 16 renders, each at most 512².
- The draft checklist shows failing metrics as unmet.

**Steps.**
- [x] `jointGaps` with a test.
- [x] `aliasing` and `stillness` with tests.
- [x] `fidelity` through the editor reference path; test.
- [x] Schema, exports, instructions, checklist wiring; tracker done.

## Q14 · `rig_character` tool (Phase C)

**Problem.** Rigging a character takes the model many error-prone calls: import, pivots, parenting, meshes.

**Design.**
- One reference tool: `rig_character { referenceIndex, name, fit, parts: [{ name, outline, parent? }], mesh?:
  "auto" | "none" }`. It runs, in one undo step:
  1. the fitted import (Q1);
  2. ownership and underpaint (done);
  3. joint pivots (Q8);
  4. seam feathering (Q6);
  5. meshes (Q7) on parts whose aspect ratio is above 2.5 or whose names match limbs, tails, ears or hair.
- It returns the bone tree, the mesh summary and Q5 warnings.
- The instructions make it the primary path for illustrated characters. `import_reference_parts` stays for other
  cases.

**Acceptance.**
- An end-to-end test on a constructed character returns a valid document whose bones and meshes match the request.
  Undo removes everything.
- A live run on the owner's pink character (ask the owner for the image) is recorded in the log with a description of
  the result.

**Steps.**
- [x] Compose the pipeline; test.
- [x] Schema, exports, instructions; test.
- [ ] Live check with the owner; tracker done.

## Q15 · Model routing per stage

**Problem.** One model does planning, editing and review at one effort level. Strong reasoning matters most when
planning and reviewing.

**Design.**
- Add a "Quality mode" option in AI Settings (off by default).
- When it is on, the gateway runs two passes with the CLI agents:
  - a plan-and-build pass with the user's model at its effort;
  - then a review-and-fix pass with the strongest model of the same account at high effort, given the draft and the
    `quality_report` from Q13. The strongest model is a fixed preference list per provider in the gateway, chosen
    from the account's `models` list (`/v1/agent/local`).
- Both passes run inside one draft, so the user still accepts once.

**Acceptance.**
- The gateway test runs two fake CLI passes in order. The second pass gets the first's summary, and both share one
  run id.
- The setting persists, and the editor shows which models ran in the turn's log.

**Steps.**
- [x] Setting and request field; gateway parse; test.
- [x] Two-pass orchestration in the gateway (a CliPlanner chain); test.
- [x] Editor log display; tracker done.

## Q16 · Quality evaluation suite

**Problem.** There is no repeatable measure of output quality, so changes cannot be compared.

**Design.**
- Extend `packages/agent-gateway/eval` (the `hard.ts`, `hard-suite.json` and `brief-score.ts` pattern) with cases
  built around references: the pink character (from the owner), the padlock, a neon button, and an SVG logo.
- Each case runs a real model when its CLI is signed in, using `VBIE_EVAL_LIVE=claude|codex|gemini`.
- Score each case with the Q13 `quality_report` metrics, plus the brief checklist.
- Write `eval-quality.json` and `eval-quality.md` with per-metric scores. Compare them to the last committed baseline
  in `packages/agent-gateway/eval/baseline-quality.json`.

**Acceptance.**
- The runner works offline with fake planners in tests. Live runs are opt-in.
- The report flags any metric that regressed by more than 10% against the baseline.

**Steps.**
- [x] Case format and fake-planner test.
- [x] Live runner for the CLI agents (opt-in).
- [x] Baseline file and regression check; tracker done.

## Q17 · Reference analysis up front

**Problem.** The model often skips `analyze_reference`, then guesses colors and part bounds.

**Design.**
- When a draft starts with still references, the editor runs `core.referenceTool('analyze_reference', { colors: 8 },
  source)` for each still, before the first model call. It puts a compact summary in the run prompt context:
  - the top 8 hex colors with their shares;
  - the subject's bounds;
  - the 8 largest regions' normalized bounds.
- The summary is bounded at 600 characters per image.
- The model is told that this analysis exists, so it does not repeat it.

**Acceptance.**
- In a test, a draft started with a PNG reference sends the summary in the gateway request body (`analysis` per
  frame, validated by the gateway).
- The summary appears in the model's prompt for both DeepSeek and the CLI agents (tests).

**Steps.**
- [x] Editor: analyze on start; field on the frame; test.
- [x] Gateway: validate `analysis`, include it in `referenceLabel`; tests.
- [x] Instruction line; tracker done.
