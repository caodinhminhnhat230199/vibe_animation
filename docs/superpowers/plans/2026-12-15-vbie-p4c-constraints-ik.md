# P4c Implementation Plan — Constraints & IK

> Follow `RULES.md` §1–2, `AGENTS.md`, `core/AGENTS.md`, and `editor/AGENTS.md`. Work task by task on `feat/p4-text-rig`: implement with TDD, run `./scripts/check-all.sh`, commit locally, obtain independent review `Approved`, and update `docs/progress/2026-12-15-p4-progress.html`.

**Goal:** Add `IKConstraint` (`604`), `TransformConstraint` (`605`), `RotationConstraint` (`606`), `ScaleConstraint` (`607`), `DistanceConstraint` (`608`), and `FollowPathConstraint` (`609`) in format `1.4` (`rig` group `[600, 699]`, non-skippable), deterministic topological constraint + 2-bone analytic & N-bone FABRIK IK solving in `vbie-runtime`, canonical `fixtures/rig-ik.vbie.json` conformance across Rust/Web/Flutter, `vbie-editor-core` + `@vbie/editor` `ConstraintsSection` & overlay target links, iOS Simulator verification, `ADR-0008 (P4c)`, Phase 4 results HTML page, and local fast-forward merge of Phase 4 into `main`.

---

### Task 1: Format `1.4` Registry (`rig` Group `604–609`, Props `609–621`), Codegen & Format Validation
- Widen `spec/registry.json` to `1.4`: enum `DistanceMode` (`limit`, `min`, `max`), types `IKConstraint` (`604`, `Bone` parent), `TransformConstraint` (`605`), `RotationConstraint` (`606`), `ScaleConstraint` (`607`), `DistanceConstraint` (`608`), `FollowPathConstraint` (`609`) on node parents, add them to `302 objectId` `targets`, and add props `609..=621` (`constraintTargetId`, `strength`, `invertDirection`, `chainCount`, `copyX`, `copyY`, `copyRotation`, `copyScale`, `offsetAngle`, `distance`, `distanceMode`, `pathOffset`, `orient`).
- Regenerate Rust/TS/Dart schemas (`cargo run -p vbie-codegen`) and update `1.4` round-trip / `1.5` rejection tests in `vbie-format`, `@vbie/web`, and `vbie_flutter`.

### Task 2: `vbie-runtime` Deterministic Constraint & IK Solver
- Add `sample_point_and_tangent` in `vbie-runtime/src/geom/measure.rs`.
- Add `ConstraintDef` topological builder (`build/constraints.rs`, Kahn's + `Reverse(file_index)`, `MAX_CONSTRAINTS = 256`, bone chains `1..=16`) and deterministic `f64` solver (`geom/constraints/{mod,ik,spatial}.rs`: 1-bone aim, 2-bone analytic IK, N-bone FABRIK, Transform/Rotation/Scale/Distance/FollowPath).
- Integrate into `Instance`, `PathCache`, `emit.rs`, and `NodeView` hit-testing with zero overhead when `!board.has_constraints`. Add `tests/rig_constraints.rs`, pass `>= 90%` coverage and `./scripts/check-all.sh`.

### Task 3: Canonical `fixtures/rig-ik.vbie.json`, Goldens & 3-Runtime Conformance
- Author canonical `fixtures/rig-ik.vbie.json` (`360×240`, format `1.4`, skinned 2-bone IK arm tracking a FollowPath target, 3-bone FABRIK tail, plus Distance/Rotation/Transform/Scale props).
- Generate ONLY `rig-ik` draw-list & PNG goldens, inspect PNGs, register across Rust/Web/Flutter (`128` draw lists / `64` PNGs) + pre-P3 rejection check, update `fixtures/README.md`, pass `./scripts/check-all.sh`.

### Task 4: Editor Core Constraint Commands & Queries (`vbie-editor-core` + `vbie-editor-wasm` + TS Bridge)
- Add `Command::AddConstraint` (`vbie-editor-core/src/constraints.rs`), widen `Query::Rig` (`rig_query.rs`) with `constraints`, update `summary.rs` & `tests/ai.rs`, rebuild `vbie-editor-wasm`, mirror TS types (`editor/src/core/types.ts`), pass `>= 90%` coverage and `./scripts/check-all.sh`.

### Task 5: `@vbie/editor` `ConstraintsSection` Inspector & Constraint Target Overlay
- Add `editor/src/panels/ConstraintsSection.tsx` in `DesignPanel.tsx`, constraint target links in `viewport/overlay.ts` + `Viewport.tsx`, tests in `editor/test/constraints-section.test.tsx`, pass `tsc`, `eslint`, `vitest`, `vite build`, `./scripts/check-all.sh`.

### Task 6: P4c Walkthrough, iOS Rebuild, Screenshots, `ADR-0008 (P4c)`, P4 Results Page & Local Merge
- Headless Chrome `@vbie/editor` + `web-gallery` walkthrough (`p4c-editor-ik.png`, `p4c-gallery-web.png`), rebuild `VbieFFI.xcframework` & capture iOS Simulator (`p4c-gallery-flutter.png`), measure WASM/FFI sizes, extend `ADR-0008`, write `docs/progress/2026-12-15-p4-results.html`, update docs + archive ledger, pass `./scripts/check-all.sh`, get `Approved` review, and fast-forward merge `feat/p4-text-rig` locally into `main`.
