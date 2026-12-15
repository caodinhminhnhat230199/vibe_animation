# Ledger — plan: docs/superpowers/plans/2026-12-15-vbie-p4a-text.md

Branch feat/p4-text-rig (base 1bb9e0d). Local commits only. Progress page: docs/progress/<phase>-progress.html (update after every task: `PROG=<page> scripts/sdd/progress.py …`).

## Rulings
<!-- One line each: "Ruling: <decision> — <reason> — cost: <what it gives up>". Rulings override task briefs.
     Add rulings later tasks depend on to shared-contracts.md too; move long-lived ones into an ADR at the end. -->
- Ruling: plan Calls accepted as written.
- Ruling: reviewer reports with Spec ✅ and zero Critical/Important but no Assessment line count as Approved.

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
- Task 1: complete (`8e92c03..98cefef`), review Approved (1 minor/deferred note: add positive `KeyedProperty`/`Listener` targeting `Text`/`TextRun` test in later P4a task); full `scripts/check-all.sh` ok.
- Task 2: complete (`3f25264..d00ec27`), round 1 fixed combining-mark `letterSpacing`, early shaping budgets, and `MAX_OUTLINE_VERBS`/`MAX_GLYPHS_PER_TEXT` test coverage (`8/8` `text_unit` tests, `scripts/check-all.sh` ok) -> review Approved.
- Task 3: complete (`2e2145a..5cb859e`), round 1 fixed resolved `[bw, bh]` clip rect & empty-clip guard, `dynamic`/`needs_layout` tracking, duplicate `reset` sync, stronger `text_scene` assertions (`98.07%` `vbie-runtime` coverage, `scripts/check-all.sh` ok) -> review Approved.
- Task 4: complete (`2d39712..2205eff`), `vbie_set_text`/`vbie_get_text` + `cbindgen` + keep-alive, `vbie-wasm`, `@vbie/web`, `@vbie/react`, `vbie_flutter` pre-load queue + paused-view repaint, `scripts/check-all.sh` ok -> review Approved (3 minor/deferred doc & edge-case test notes).
- Task 5: complete (`4282744..a5da4f4`), canonical `fixtures/text.vbie.json` (`1.2`), `text` goldens (`16` `.bin`/`.txt` files, `4` PNGs; suite totals `112` `.bin` frames / `56` PNGs across 14 fixtures), 3-runtime conformance + negative tests (`overrides.json` `maxBeyondPermille: 36`), pre-P3 1.0 CLI rejection, WASM `1,278,829 B` (`429,060 B` gz) / FFI `1,769,168 B`, `scripts/check-all.sh` ok -> review Approved.
- Task 6: complete (`a5da4f4..c58e1a4`), round 1 fixed auto-sized `Text` `size::expand` fallback, pre-decode base64 bound check, `sm_edit.rs`/`types.ts` error/comment wording, and delete+undo/NaN/summary-byte tests (`vbie-editor-core` `96.42%` coverage, `scripts/check-all.sh` ok) -> review Approved.
- Task 7: complete (`c58e1a4..140d0ae`), round 1 fixed `DefaultFontLoader` error capture/preload, `RunTextControl` unmount/revert/Enter handling, `makeEdit` font import error alert + clear, `TextTool` Shift/Alt overlay, and disabled button styling (`48/48` editor test files, `335/335` tests, `scripts/check-all.sh` ok) -> review Approved.
- Task 8: complete (`2a437f7..41b6f44` + doc fix round 1), fixed `TextSection` CSS flex/grid layout (`theme.css`), captured & inspected `p4a-{editor-text,gallery-web,gallery-flutter}.png` (`vbie-cli validate` `format 1.2` ok, iOS Simulator `VbieFFI.xcframework` rebuilt), authored `docs/adr/0008-text-and-rig.md`, updated docs/ROADMAP/HANDOFF/progress HTML, archived ledger.
