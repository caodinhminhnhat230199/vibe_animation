# SDD ledger — plan: docs/superpowers/plans/2026-12-08-vbie-p1b-shapes-animation.md

Spec: docs/superpowers/specs/2026-12-08-vbie-p1-design.md (P1b); branch feat/p1-format-v1 (base c75487e). User: local commits only; proceed without questions; present results at end.

## Rulings
- Ruling: plan-author calls (plan §Calls, 24 items incl. since=1.0 for P1b, Group only, DashSegment children, KeyframeColor type, interpolator types, Easing easeIn/Out/InOut, one path per Shape, pre-order path ids, blend via LAYER_BEGIN, opacity layer rule, origin pivot, CLIP_PATH relative matrix, gradient normalization in core, path lifecycle DEFINE/UPDATE/FREE, effects on Strokes only with 0.1 tolerance and 10k dash cap, Spring/Elastic formulas, f64 transcendental math, speed>0 only, image ids, float/color keyframes only, vertex handle offsets, keys, t####/s#### goldens) accepted as rulings — the plan author weighed them against the design — cost: listed in ADR-0004 for later revision.
- Ruling: reviewer reports with Spec ✅ and zero Critical/Important but no Assessment line count as Approved (carried from P1a).

## Pre-flight
Plan by opus with self-review; tasks: T1 registry → T2/T3 draw list → T4/T5 geometry+effects (pure) → T6 animation → T7 scene graph → T8 shapes/paint → T9 clip/images → T10 animated geometry/effects → T11 kitchen sink/ADR. Controller relies on per-task reviewers against shared contracts.

## Progress
- Task 1: dispatched (base c75487e, sonnet)
- Task 1: implementer DONE (f0edbd1) → review
- Task 1: complete (commits c75487e..f0edbd1, review clean)
- Task 1: minor (deferred → P1c Flutter): generated Dart enums BlendMode/StrokeCap/StrokeJoin collide with dart:ui names — import with prefix/show in Flutter replay
- Task 1: minor (deferred): clash test covers few names
- Task 2: dispatched (base f0edbd1, sonnet)
- Task 2: implementer DONE (9f06fc2); note: implementer edited encode_fill_linear_bytes expected bytes to match code → reviewer must check vs contract → review
- Task 2: complete (commits f0edbd1..9f06fc2, review clean; fill_linear bytes independently verified vs contract)
- Task 2: minor (deferred): decoder.rs 546 lines (split tests out if Task 3 grows it → carried to Task 3); cap/join names inline in debug.rs
- Task 3: dispatched (base 9f06fc2, sonnet)
- Task 3: implementer DONE (13da4e1, amended locally before review, unpushed) → review
- Task 3: complete (commits 9f06fc2..13da4e1, review clean)
- Task 3: minor (deferred): define_image `as u32` truncation >4GiB; BlendMode ALL order only endpoint-tested; enum from_u8 shape differs
- Task 4: dispatched (base 13da4e1, sonnet)
- Task 4: implementer DONE (4f7dde5); geom/mod.rs has allow(dead_code) → remove in Task 7 → review
- Task 4: review Approved but 1 Important (points u32 unbounded → huge alloc) → fix round 1
- Ruling: polygon/star clamp vertex count to max 1024 points — bounds memory on hostile files; designers never need more — cost: >1024-point polygons render as 1024
- Task 4: fix round 1/5 (1 addressed, 0 open; commits 4f7dde5..9db1f66; f1e0a59 intermediate commit red locally, fixed by 9db1f66)
- Task 4: complete (commits 13da4e1..9db1f66)
- Task 4: minor (deferred): sharp-vertex-0 test uses duplicate points (weak); closing-cubic test asserts verbs only; NaN/negative inner_radius/size must be sanitized upstream (Task 7/8); geom/mod.rs allow(dead_code, unused_imports) → remove in Task 7
- Task 5: dispatched (base 9db1f66, opus — path measuring/trim/dash math)
- Task 5: implementer DONE_WITH_CONCERNS (d21c34a), 668 lines incl ~300 tests → review (opus)
- Ruling: sequential trim across several contours starts the wrapped part with a new M; only a single closed contour continues the subpath — matches the plan's "closed contour continues" rule per contour — cost: a seam cap on multi-contour sequential wraps.
- Ruling: a dash crossing a closed contour's start point is two subpaths (not joined) in P1 — brief does not ask for join — cost: visible cap seam on dashed closed shapes with round/square caps; revisit in P1c if image goldens vs reference disagree.
- Task 5: complete (commits 9db1f66..d21c34a, review clean (opus); 4 test values hand-verified)
- Ruling: dash cap estimate becomes (ceil(len/sum)+1)×pairs so "at most 10 000 dashes" holds exactly — plan formula undercounts by 1 per pair per contour — cost: one more fallback to undashed near the cap. Carried into Task 10.
- Task 5: carry → Task 10: extract() must honor continue_subpath on the verbatim branch; add tests: mid-cubic cut (t0>0,t1<1), synchronized wrap on closed contours, sequential multi-contour wrap starts with M, dash on a cubic + per-contour phase restart; make dash_too_many assertion non-vacuous
- Task 5: carry → Task 11 ADR-0004: dash at closed-contour start is unjoined (differs from Skia SkDashPath); determinism wording "correctly rounded ops (sqrt) may stay f32"
- Task 5: minor (deferred): Vec per cut piece (per-frame alloc); trim comment overclaims exactness
- Task 6: dispatched (base d21c34a, sonnet)
- Task 6: implementer DONE (537b5cd); no RED; KeyframeColor not loaded yet (Task 7) → review
- Task 6: complete (commits d21c34a..537b5cd, review clean; 3 pinned values hand-verified)
- Task 6: carry → Task 7: speed ≤0 no-playback test; remove geom/mod.rs allow(dead_code, unused_imports); load KeyframeColor + color slots
- Task 6: minor (deferred): lerp_color NaN p → transparent; infinite damping → undamped; stale test name sample_empty_is_zero
- Task 7: dispatched (base 537b5cd, opus — scene graph, central integration)
- Task 7: implementer DONE_WITH_CONCERNS (dee136a), cov 97.81%, goldens identical, new groups + bounce/s* goldens → review (opus)
- Ruling: interface items unused in T7 (ClipDef, clips, PathDef.inputs, generate's done, File.assets) are added by T9/T10 when first used — clippy -D warnings forbids dead code — cost: T9/T10 extend signatures.
- Ruling: draw_scene takes fit: Mat2D — it emits the fit TRANSFORM — cost: none.
- Ruling: .gitignore negation for core/crates/vbie-runtime/src/build/ accepted — cost: none.
- Ruling: MAX_DEPTH 256 — nodes nested deeper are dropped — prevents stack overflow on hostile files — cost: >256-deep scenes truncated (record in ADR-0004).
- Ruling: opacity clamped to [0,1] in the emitter — values >1 are meaningless — cost: none (record in ADR-0004).
- Task 7: geom/mod.rs allow(dead_code) kept until T8/T10 use the generators → carry to T10
- Task 7: review Needs fixes (2 Important: O(KP×boards) target lookup; origin can produce ±inf TRANSFORM) + Minor 1 (push Shape PathDef before paints) + Minor 3 (from_trs sin_cos in f64 if bounce bytes unchanged) → fix round 1
- Task 7: fix round 1/5 (4 addressed, 0 open; commits dee136a..d65f6ad)
- Task 7: complete (commits 537b5cd..d65f6ad)
- Task 7: minor (deferred, final triage): finite local matrices can still overflow when composed with parents on the platform; non-finite guard is per node only
- Task 8: dispatched (base d65f6ad, sonnet)
- Task 8: implementer DONE_WITH_CONCERNS (7560f5d), cov 97.8%; no RED; non-finite guards beyond brief → review
- Ruling: non-finite gradient geometry → solid of last stop; NaN stop position → 0; non-finite stroke thickness → stroke skipped; non-finite miterLimit → 4 — keeps every draw-list value finite — cost: hostile files render simplified (record in ADR-0004).
- Task 8: complete (commits d65f6ad..7560f5d, review clean; 4 golden lines hand-checked)
- Task 8: carry → Task 9: -0.0 stop position normalize (+0.0) before sort; unit tests on resolve_paint for non-finite rulings
- Task 8: minor (deferred): file-order test only one direction; radial/multi-stop stroke only golden-covered
- Task 9: dispatched (base 7560f5d, sonnet)
- Task 9: implementer DONE (f118238), cov 97.83%; no RED; empty artboard-level clip → empty draw list → review
- Task 9: complete (commits 7560f5d..f118238, review clean (opus); clip matrix hand-verified)
- Ruling: an inexpressible artboard-level clip yields a frame with only definitions (DEFINE_*), no scene, no fit SAVE/RESTORE — nothing would be visible anyway — cost: record in ADR-0004.
- Task 9: carry → Task 10: test pinning W⁻¹·S order (non-commuting case, e.g. expect tx 80 not 30); test for inexpressible artboard-level clip (defines present, no SAVE, second draw no defines); split emit.rs (381 lines) — move clip/world-transform code to its own module before adding effects
- Task 9: minor (deferred): unknown mime silently png; image ids derived in two places
- Task 10: dispatched (base f118238, opus — path lifecycle + effects integration)
- Task 10: implementer DONE_WITH_CONCERNS (98e6e44), cov 98.43%, RED/GREEN, goldens identical; concerns size-only → review (opus)
- Task 10: complete (commits f118238..98e6e44, review clean (opus); UPDATE/FREE/re-DEFINE visible in s#### goldens)
- Task 10: carry → Task 11: kitchen-sink fixture should animate a base geometry (vertex x) under a Stroke with TrimPath (both UPDATE_PATH base + effect); test that dirty survives a zero-view draw; move instance.rs bounce tests to tests/ (408 lines)
- Task 11: dispatched (base 98e6e44, sonnet)
- Task 11: implementer DONE (728b3ea), cov 98.18%, web 13, flutter 21 → review
- Task 11: complete (commits 98e6e44..728b3ea, review clean)
- Task 11: minor (deferred): kitchen-sink base/effect update test asserts >=2 only (should check ids 35+36); artboard "B" never drawn; ADR-0004 lacks Spring fallback note; no jpeg in kitchen sink
- Final review P1b: dispatched (opus) over c75487e..728b3ea
- Final review P1b: With fixes — 5 Important + 4 minors → one fix wave (final-fix-findings.md)
- Ruling: per-artboard geometry budget 2 000 000 generated points per pose; over-budget paths are empty (FREE) — bounds memory on tiny hostile files — cost: extremely dense scenes lose paths (ADR).
- Ruling: replay contract (ADR-0004): images async (skip until decoded), decode failure/unknown id skip, DEFINE replaces, stretch, bilinear clamp-to-edge no mipmaps, EXIF ignored; gradients pad, unpremultiplied sRGB, radial inner 0 focal=center; ops on unknown/freed path skipped; layers transparent, inherit transform+clip, W3C separable blend source-over through clip at begin; clips anti-aliased — chosen as the common denominator of Canvas2D, Flutter and tiny-skia — cost: platform defaults (e.g. Flutter FilterQuality.none) must be overridden in P1c.
- P1b fix wave: DONE_WITH_CONCERNS (728b3ea..d6a083b, 6 commits); 290 Rust tests, cov 98.42%; amp probe 430→116 MB → scoped re-review
- P1b fix wave re-review: 8/9 addressed; finding 3 partial (one Shape's concatenated geometry built whole before the budget check → ~1 GB RSS from a 3 MB file, ~3.5 GB possible)
- Ruling (breaker, load-bearing): budget must be enforced inside generate/geometry (pass remaining budget, stop before each extend) — security-relevant memory DoS on untrusted files — carried as the FIRST task of the P1c plan, before any replay work. Cost if wrong: none; it is a small local change.
- P1b: parked → P1c: ADR:39 debug clamp wording (text lossy, .bin authoritative); pin whether LAYER_END restores transform/clip; P1c notes: Dart roundToDouble (round() throws on NaN/inf), TS integer part via (n - n % 1000)/1000; measure.rs dist in f32 (overflow near 1.8e19, safe because dropped) inconsistent with f64 length; T1 Dart enum names collide with dart:ui (import prefix); add a real JPEG to images fixture
- P1b: COMPLETE (c75487e..d6a083b)
