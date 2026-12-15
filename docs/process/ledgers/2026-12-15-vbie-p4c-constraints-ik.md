# Ledger — plan: docs/superpowers/plans/2026-12-15-vbie-p4c-constraints-ik.md

Branch `feat/p4-text-rig` (continuing after P4b `fd1bbd4`, merged locally `--ff-only` into `main` at close-out). Local commits only. Progress pages: `docs/progress/2026-12-15-p4-progress.html`, `docs/progress/2026-12-15-p4-results.html`.

## Rulings
- P4a and P4b rulings carry forward; extend `rig` `[600, 699]` with non-skippable `since: "1.4"` constraint types `604..=609` (`IKConstraint` under `Bone`; spatial/FollowPath under scene nodes), props `609..=621` (`constraintTargetId` `609` separate from skippable `400 targetId`), and widened `302 objectId` targets (`KeyedProperty`).
- Constraints evaluate in Kahn topological order (`Reverse(file_index)` tie-breaking among ready nodes, deterministic file-order fallback on cycles) after base animation & before LBS skinning and path/text emission (`has_constraints` two-phase `Instance` / `PathCache`), capped at `MAX_CONSTRAINTS = 256` and `MAX_IK_CHAIN = 16`.
- `vbie-editor-core` validates every invariant the runtime relies on — including re-running IK target chain-exclusion when `Command::Set` or `Command::Unset` alters `chainCount` — so the editor never permits states the runtime silently disables.
- `ConstraintsSection` renders full-width via `.paint` inside `DesignPanel` using existing `:root` theme variables (`--bg-canvas`, `--bg-hover`, `--text-dim`), and `Viewport` tracks `rigDirty` so Preview exit refreshes bone/constraint overlays even when `core.revision` does not increment.

## Progress
- Task 1 (`5a7f206`): format `1.4` non-skippable `rig` constraints (`604..=609`, `DistanceMode`, props `609..=621`), regenerated Rust/TS/Dart schemas, round-trip `1.4` & `1.5` rejection tests, `scripts/check-all.sh` ok -> review Approved (`4cf23746`).
- Task 2 (`6b702c9`): `vbie-runtime` topological constraint builder & `f64` IK/spatial solver (`sample_point_and_tangent`, `SolverCtx`/`SceneInput`, two-phase `PathCache`, `emit` & `hit::node_hit` integration, 4 integration tests, `96.79%` runtime coverage, `scripts/check-all.sh` ok) -> review Approved (`b9db1ec1`).
- Task 3 (`91deb7c`): `fixtures/rig-ik.vbie.json` (`1.4`, 94 objects), `rig-ik` goldens only, 3-runtime conformance (`Web 301`, `Flutter 156+7`, `overrides.json` `6‰`), pre-P3 `1.0` rejection, `scripts/check-all.sh` ok -> review Approved (`974c491c`).
- Task 4 (`caf17ca`, `4d15433`): `Command::AddConstraint`, `ConstraintKind`, `DistanceMode`, widened `Query::Rig` constraints (`parentPos`/`targetPos`), `validate_set`/`validate_unset` `chainCount` fix, `tests/constraints.rs`, `vbie-editor-wasm` & TS bridge, `scripts/check-all.sh` ok -> review Approved (`7e5ce98c`).
- Task 5 (`d38c8ff`, `1037bd6`): `ConstraintsSection` + `constraints.ts` + `drawConstraints` overlay, fixed `.paint` layout/CSS tokens/`rigDirty`, `constraints-section.test.tsx`, `scripts/check-all.sh` ok (349 editor / 664 JS/TS) -> review Approved (`b4a46cb7`).
- Task 6: Chrome CDP walkthrough (`p4c-editor-ik.png` exported 11 objects validated as format `1.4`; `p4c-gallery-web.png` ~60.8 fps), `scripts/build-ios.sh` + iOS Simulator `rig-ik` (`p4c-gallery-flutter.png` 60 fps, build p90 2.2 ms, raster p90 1.0 ms; temporary source reverted cleanly), release WASM (`1,324,973 B` raw / `448,892 B` gz) & FFI (`1,827,088 B`), `ADR-0008` P4c, `2026-12-15-p4-results.html`, updated docs (`AGENTS.md`, `ROADMAP.md`, `HANDOFF.md`, `BACKLOG.md`), full `scripts/check-all.sh` ok, review Approved, local `--ff-only` merge into `main`.

## Deferred
- Minor (deferred to `docs/BACKLOG.md`): pole targets for 2-bone/chain IK, visual drag gizmos for constraint distance/offset handles, and cyclic constraint diagnostic warnings in `vbie validate`.
