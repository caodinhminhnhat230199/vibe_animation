# P4b Implementation Plan — Bones & Skinning

> Follow `RULES.md` §1–2, `AGENTS.md`, `core/AGENTS.md`, and `editor/AGENTS.md`. Work task by task on `feat/p4-text-rig`: implement with TDD, run `./scripts/check-all.sh`, commit locally, obtain independent review `Approved`, and update `docs/progress/2026-12-15-p4-progress.html`.

**Goal:** Add `Bone` transform hierarchy (`600`), linear blend `Skin` (`601`) / `SkinBone` (`602`) / `VertexWeight` (`603`) in format `1.3` (`rig` group `[600, 699]`, non-skippable), deterministic vertex & cubic-tangent skinning in `vbie-runtime`, canonical `fixtures/rig-skin.vbie.json` conformance across Rust/Web/Flutter, `vbie-editor-core` + `@vbie/editor` Bone tool (`B`) & `RigSection`, and iOS Simulator verification.

---

### Task 1: Format `1.3` Registry (`rig` Group `600–699`), Codegen & Format Validation
- Widen `spec/registry.json` (`format: 1.3`, non-skippable `rig` `[600, 699]`, types `Bone`/`Skin`/`SkinBone`/`VertexWeight`, props `600–608`, `Bone` as node parent & animatable target).
- Regenerate schemas (`cargo run -p vbie-codegen`) and verify Rust/TS/Dart format/version tests (`1.3` round-trip, `1.4` rejection, `1.0–1.2` `minRuntime` preserved).
- Pass `./scripts/check-all.sh`, commit, review, update progress page.

### Task 2: `vbie-runtime` Bone Hierarchy & Linear Blend Skinning
- Implement `core/crates/vbie-runtime/src/geom/skin.rs` (`f64` math cast once to `f32`, `MAX_BONES_PER_SKIN = 64`, `MAX_WEIGHTS_PER_VERTEX = 4`, singular matrix & weight edge guards).
- Integrate `NodeKind::Bone` into `model/`, `build/scene.rs`, `emit.rs`, `hit.rs`, and `SkinDef`/`SkinBoneDef`/`VertexWeight` deformation into `geom::points_path` + `PathCache` (`world_transforms` + dirty tracking + `UPDATE_PATH`).
- Pass `rig_skin` integration tests, `vbie-runtime` >= 90% coverage, `./scripts/check-all.sh`, commit, review, update progress page.

### Task 3: Canonical `fixtures/rig-skin.vbie.json`, Goldens & 3-Runtime Conformance
- Author `fixtures/rig-skin.vbie.json` (format `1.3`, articulated `RootBone -> UpperArm -> ForeArm -> HandBone` + smooth cubic skinned limb + animated bend).
- Generate ONLY `rig-skin` draw-list and PNG goldens (`VBIE_UPDATE_GOLDEN=1`), visually inspect `t0000..t1000`, register across Rust/Web/Flutter conformance (with negative tests), check pre-P3 `1.0` rejection, update `fixtures/README.md`.
- Pass `./scripts/check-all.sh`, commit (`VBIE_GOLDEN_OK=1`), review, update progress page.

### Task 4: Editor Core Rig Commands & Queries (`vbie-editor-core` + `vbie-editor-wasm` + TS Bridge)
- Implement `vbie-editor-core/src/rig.rs` (`AddBone`, `BindSkin`, `SetVertexWeights`, `Query::Rig`) + full `Bone` support in `is_node`, `transform`, `ungroup`, `measure` (`bounds`/`hitTest`), `summary`, and `tests/ai.rs`.
- Rebuild `vbie-editor-wasm`, mirror types & `core.rig()` in `editor/src/core/`, add unit/integration tests.
- Pass `vbie-editor-core` >= 90% coverage & `./scripts/check-all.sh`, commit, review, update progress page.

### Task 5: `@vbie/editor` Bone Tool (`B`), Bone Overlay & `RigSection` Inspector
- Add `BoneTool` (`B`, click drop or drag length+rotation, Esc to `select`) + toolbar/shortcuts integration, canvas `drawBones` overlay (`Viewport.tsx` + `overlay.ts`), and `RigSection` in `DesignPanel` (Bone length + Animate ◆ keyframe toggle; `PointsPath` Skin bind/unbind & vertex weight editing).
- Pass `tsc`, `eslint`, `vitest`, `vite build`, `./scripts/check-all.sh`, commit, review, update progress page.

### Task 6: P4b Walkthrough, iOS Rebuild, Screenshots, `ADR-0008 (P4b)` & P4c Hand-off
- Walkthrough `@vbie/editor` (draw Bones + bind Skin + Animate, export format `1.3` validated with `vbie-cli`) and `web-gallery`, rebuild `VbieFFI.xcframework` & capture iOS Simulator `rig-skin.vbie.json`, inspect `p4b-*.png`.
- Extend `docs/adr/0008-text-and-rig.md` (`## P4b — Bones & Skin`), update `AGENTS.md`/`core/AGENTS.md`/`editor/AGENTS.md`/`ROADMAP.md`/`HANDOFF.md`/`p4-progress.html`, archive ledger, pass `./scripts/check-all.sh`, commit, get independent review `Approved`, and hand back to plan **P4c — Constraints & IK**.
