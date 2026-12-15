# Ledger — plan: docs/superpowers/plans/2026-12-15-vbie-p4b-bones-skin.md

Branch feat/p4-text-rig (base 178f172). Local commits only. Progress page: docs/progress/2026-12-15-p4-progress.html.

## Rulings
- P4a rulings carry forward; format `rig` group `[600, 699]` uses non-skippable `since: "1.3"`.
- Vector `PointsPath` skinning emits deformed outlines via standard `UPDATE_PATH` (keeping reserved opcode `0x13 VERTICES` for future image-mesh deform).
- `SetVertexWeights` requires a Skin on the vertex's PointsPath and every referenced Bone to belong to that Skin. Otherwise the runtime silently ignores the weight. Deleting a `Skin` cascades sibling `VertexWeight`s on the path (and any keyframes on them) in one bulk edit.

## Progress
- Task 1: complete (`77db04e..2db3b35`), format `1.3` non-skippable `rig` group `[600, 699]` (`Bone`, `Skin`, `SkinBone`, `VertexWeight`, props `600..=608`), regenerated Rust/TS/Dart schemas, round-trip + `1.4` rejection tests (`scripts/check-all.sh` ok) -> review Approved.
- Task 2: complete (`cdd0d1e`, `5f8117c`), `NodeKind::Bone`, two-pass `build/skin.rs`, pure-safe-Rust `f64` LBS (`geom/skin.rs`, `64` bones/skin, `4` weights/vertex), `PathCache` + `Instance` world_transforms dirty tracking & hit-testing (`vbie-runtime` 98.05% coverage, `scripts/check-all.sh` ok) -> review Approved.
- Task 3: complete (`04a0738`), canonical `fixtures/rig-skin.vbie.json` (`1.3`, 66 objects), `rig-skin` draw-list & image goldens, 3-runtime conformance + negative tests (`overrides.json` `7‰`), pre-P3 1.0 CLI rejection, `scripts/check-all.sh` ok -> review Approved.
- Task 4: complete (`a5ac165`, `09faed7`), `AddBone`, `BindSkin`, `SetVertexWeights`, `Query::Rig`, `Bone` support in `tree`/`bounds`/`hitTest`/`inRect`/`transform`/`size`/`summary` (`vbie-editor-core` `96.27%` coverage), rebuilt WASM + TS bridge (`336/336` editor tests), `O(N)` `rig`/`bindSkin`, `scripts/check-all.sh` ok -> review Approved.
- Task 5: complete (`b9e7d61`, `b5413fb`), Bone tool/overlay and RigSection, including full posed parent matrix for chained bones, short-drag length, per-PointsPath selection, 4-weight and 64-bone limits. New tests show RED then GREEN; `scripts/check-all.sh` passed (345 editor tests, Flutter 150+7, 97.35% aggregate line coverage, goldens untouched). Independent review Approved.
- Task 6: complete (`864333f` plus final fix round), editor/web walkthrough exported a validated 26-object format `1.3` file with two Bone-length keys; rebuilt iOS XCFramework and captured four editor/gallery screenshots; extended ADR-0008 and updated AGENTS/ROADMAP/HANDOFF/BACKLOG/progress. Task review found missing archive and inconsistent status; final part review found unbound Bone weights accepted by `SetVertexWeights`. Fixed both, kept screenshot's temporary iOS fixture default out of source, and reran `scripts/check-all.sh` (345 editor tests, Flutter 150+7, 97.35% aggregate / 96.29% editor-core / 98.07% runtime coverage, goldens untouched). Final re-review pending.
