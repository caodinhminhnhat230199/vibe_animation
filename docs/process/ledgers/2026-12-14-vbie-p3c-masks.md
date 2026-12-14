# Ledger — plan: docs/superpowers/plans/2026-12-14-vbie-p3c-masks.md

Branch feat/p3-interaction (base 74f0e6b). Local commits only. Progress page: docs/progress/<phase>-progress.html (update after every task: `PROG=<page> scripts/sdd/progress.py …`).

## Rulings
<!-- One line each: "Ruling: <decision> — <reason> — cost: <what it gives up>". Rulings override task briefs.
     Add rulings later tasks depend on to shared-contracts.md too; move long-lived ones into an ADR at the end. -->
- Ruling: plan Calls accepted as written.
- Ruling: reviewer reports with Spec ✅ and zero Critical/Important but no Assessment line count as Approved.
- Ruling: Task 2 deliberate fixture/golden update (`VBIE_GOLDEN_OK=1` on `457a7d4`) regenerated `fixtures/golden/contract/drawlist.{bin,txt}` for v1.1 opcodes `0x10..0x12` and updated `fixtures/decode-errors.txt` (`0210` -> `0213`, plus `1004`), leaving all other fixture goldens byte-identical.
- Ruling: Task 7 deliberate fixture/golden creation (`VBIE_GOLDEN_OK=1`) added `fixtures/masks.vbie.json`, `fixtures/golden/masks/*` (16 files), and `fixtures/golden-img/masks/*` (4 PNGs); all 52 images match within default conformance tolerances (`maxChannelDiff = 8, maxBeyondPermille = 5`), zero `overrides.json` entries added, and all earlier goldens untouched.
- Ruling: Task 8 unsetting of `maskMode`/`invert` uses existing `Command::Unset { id, key }` (`op: 'unset'`) in `editor/src/core/types.ts` and `vbie-editor-core/src/resolve.rs`, because `Command::Set` rejects `null` (`parse_value` / `JsonValue`); `op: 'unset'` removes both keys so `minRuntime` returns to `1.0`.

## Progress
<!-- Append-only log. Typical lines:
- Task N: dispatched (base <sha>)
- Task N: implementer DONE|DONE_WITH_CONCERNS (<sha>), <test summary>, <concerns> → review
- Task N: review Needs fixes (<Important items>) → fix round 1
- Task N: fix round 1 (<n> addressed; commits <a>..<b>)
- Task N: complete (commits <base>..<head>)
- Task N: carry → Task M / final wave: <item>
- Task N: minor (deferred): <item>
-->
- Task 1: complete (`b64bf83..36d9c48`), review Approved (zero issues); all full gates + post-commit `check-all.sh --quick` ok.
- Task 2: complete (`41ea3cd..457a7d4`), review Approved (`debug.rs` pre-existing 469 lines noted as minor/deferred); full gates + post-commit `check-all.sh --quick` ok.
- Task 3: complete (`1c672f5..122f31f`), review Approved (`task-3-report.md` line count typo + minor mask opacity test suggestion noted); full `scripts/check-all.sh` ok.
- Task 4: complete (`1311e08..b8d7f30`), review round 1 fixed test coverage gap (`mask_isolates_internal_transform_and_inherits_outer_clip` + `#80FF0000` + 20-nested pixel assertion) -> Approved; full `scripts/check-all.sh` ok.
- Task 5: complete (`353a813..a6772b1`), review Approved (2 minor/deferred notes: `try/finally` on `compositeMasked`, unclosed inner `layerBegin` robustness case); full `scripts/check-all.sh` ok.
- Task 6: complete (`7bb6ce6..47ef055`), review Approved (2 minor/deferred test-polish notes); full `scripts/check-all.sh` ok.
- Task 7: complete (`1a732de..cb14c7d`), review Approved (2 minor/deferred notes: `withoutMasks` `default` arm, `OLD_CLI` check scoping); full `scripts/check-all.sh` ok.
- Task 8: complete (`9d9f0bd..eb30f58`), review Approved (3 minor/deferred notes: `M`/`L` badge text vs `◐`, extra `invert: false` & `Stop using as mask` direct test polish, narrowed `props.invert?.mixed`); full `scripts/check-all.sh` ok.
- Task 9: complete (rebuilt iOS `VbieFFI.xcframework` so iOS Simulator Metal/Impeller matches `vbie-raster` & Web 100%, walkthrough + 3 screenshots `p3c-*.png`, `ADR-0007 ## P3c — Masks`, agent/roadmap/handoff docs, `docs/progress/2026-12-14-p3-results.html`, final `2026-12-12-p3-progress.html`), full `scripts/check-all.sh` ok -> review Approved.
- P3c & P3 COMPLETE on `feat/p3-interaction` (local commits only). Next: owner picks **P4** (text + rig) or **P6** (AI agent).
