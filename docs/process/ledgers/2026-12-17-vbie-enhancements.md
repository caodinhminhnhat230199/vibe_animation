# V2 enhancements review ledger

Review snapshot dated 2026-12-19. The [active tracker](../../ENHANCEMENTS.md) carries the remaining work. The [program plan](../../superpowers/plans/2026-12-17-vbie-enhancements-plan.md) defines acceptance.

| Task | Implementation | Fix round | Remaining acceptance |
|---|---|---|---|
| T-16 Command Palette | `a323eab` | `78fdab4` closes the palette on focus loss without preventing clicks on commands | Selection-scoped AI quick action |
| T-30 Code Handoff | `18847c3` | `ae1e42b` uses the selected machine, Web options API, valid Flutter functions and the `.ts` extension | Generated Dart controller integration with `VbieController` |
| T-31 Performance HUD | `2f0de46` | — | Count draws and layers from the active Preview |
| T-32 Figma JSON | `33243c5` | `daa0b6b` uses the active artboard and synchronizes exact native tool inventory tests. `5460160` synchronizes the Editor/WASM inventory. | Preserve multiple vector geometry entries and contours |
| T-29 Auto Layout | `430094e` | `e4bc608` reflows an existing preview after property edits | Arrange containers under plain groups and settle viewport-driven reflow |

## Rulings

- Use the selected artboard as the Figma import destination, matching its documented contract. Preserve one undo step. Verify the exact parent ID using a two-artboard document.
- The generated TypeScript controller contains runtime method bodies. Save it as `.ts`.
- Layout edits rebuild the posed instance when the active artboard uses layout. The slot-only patch path cannot rerun flex layout.
- Keep the eight open tasks in `fix` against the existing plan. Cross-wave review also found the missing React ViewModel pre-load queue (T-28), hardware renderer (T-22), and CI fuzz smoke/device measurements (T-20).

## Evidence

- Reproduced Rust failures for the native MCP tool list and shared core schema inventory after `import_figma` was added. Both exact lists now include `import_figma`.
- Reproduced and fixed the active-artboard import, invalid handoff snippets, palette focus loss and stale preview layout. The focused tests cover these fixes.
- The Batch 4 reviewer examined `bd318ee..33243c5`. The cross-wave reviewer sampled package boundaries, format compatibility and acceptance claims for Waves 1–5 and T-27–T-29. Both verdicts required fixes. The reviewer approved the fix round `33243c5..e4bc608` within its scope.
- The results page records the gate and benchmark evidence measured during this handoff. The screenshots cover Chrome UI behavior. Device performance and live provider before/after timings remain open.
- Full `scripts/check-all.sh` passed at `5460160` with 788 passing Rust tests, 951 passing JS/TS tests, and 215 passing Flutter tests. Line coverage reached 93.49% aggregate, 92.27% editor-core, and 92.51% runtime. The script leaves the existing opt-in release benchmark ignored. Goldens stayed unchanged.

## 2026-12-19 acceptance round (T-16, T-20, T-22, T-28–T-32)

Base: 6cfbebf, main. Synced with origin.

## Execution

- T-22: isolate wgpu backend and its measurement.
- T-29: isolate nested and viewport-aware auto layout.
- T-28/T-30: React ViewModel load parity and Dart wrapper integration.
- T-16/T-31: Editor palette and HUD.
- T-32: Figma vector geometry.
- T-20: CI fuzz smoke and device benchmark harness, verify connected hardware.
- Independently review each change, run the full gate on integrated main, update release records from evidence.

## Rulings

- Keep reference content and existing goldens stable. Hardware performance must be measured on devices present in this session.
- Fuzz smoke tooling (nightly-2026-12-01, cargo-fuzz 0.13.2) is installed only in the session scratch dir (RUSTUP_HOME/CARGO_HOME), never in ~/.rustup.
- No phone is connected (two iPhones offline, no Android). Device rows in ADR-0002 stay pending; the harness was checked on the iOS Simulator (debug) and the in-app browser only for behaviour, not numbers. The in-app browser pane is throttled (1 fps), so its numbers are not recorded.
- Merging the feature branches into main is the owner's call (RULES §1); branches stay apart until asked.

## State (Claude session, resumed after Codex stopped)

- T-16, T-31: on main (fa32e82, ef53a50).
- T-20: on main (1ffac16). Fuzz smoke passed locally: 4 targets x 2000 runs, 81 s.
- T-22: feat/enh-w4-t22-wgpu f92f7d5. Hardware parity test re-run green on Metal.
- T-28/T-30: feat/enh-w6-t28-t30-parity c6a9406, dc29c9e. check-codegen-types.sh green; Flutter plugin 208 tests green.
- T-29: feat/enh-w6-t29-layout 53a2de1. Runtime tests green.
- T-32: feat/enh-w6-t32-figma a865d2e. editor-core tests, clippy green.
- Reviews: diffs in .sdd/2026-12-19-v2-acceptance/<task>/review.diff; three fresh reviewers dispatched.

## Review round 1 (fresh reviewers)

- Approved: T-20, T-29, T-28/T-30 (minors carried, see below).
- Needs fixes, fixed: T-22 -> 14372ce (strict parity + control, 256-point cap, Restore parity, error scopes, check-all hardware gate); T-32 -> 92dce72 (center on size, skip empty entries); T-31 -> a010c86 (core counting rules + parity test vs perfReport). T-20 minor: core/fuzz/.gitignore.
- Carried minors: palette action hidden (not disabled) while agent runs; Flutter BenchmarkTiming idle-gap restart; FpsMeter.tsx web test; fuzz job relies on rustup auto-install of 1.100.1; layout Web rounds device px vs Flutter logical px; TS/Dart layout tests assert weakly; React non-finite setNumber pre-load silent; codegen script does not lint *.g.dart; bare VM names for component-only VMs; figma 4096-segment cap rejects whole file; figma_import.rs 860 lines.
- Fix round re-review dispatched.
- Fix round re-review: all three approved. Follow-ups b9f9179 (debug timing margin), dde16ce (layerEnd test).
- New carried minors: parity check no longer pins interior colour exactly; MAX_CHANNEL_DIFF calibrated on Metal only; CI does not lint `hardware`; rotated RECTANGLE/ELLIPSE still sized from the AABB (pre-existing); skipped Figma entries not counted; HUD counting rules duplicated in TS (expose inspect_draw_list via WASM later).
- Next: owner decides whether to merge the four branches into main; then check-all on integrated main, ENHANCEMENTS.md rows, results page.

## Close-out

- Merged feat/enh-w6-t29-layout, feat/enh-w6-t28-t30-parity, feat/enh-w4-t22-wgpu and feat/enh-w6-t32-figma into main at 7a6dffe on the owner's request. The only conflict was core/Cargo.lock; resolution adds `svgtypes` to vbie-editor-core's dependency list.
- Full scripts/check-all.sh passed at 7a6dffe: 797 Rust tests (2 ignored), line coverage 93.67% aggregate / 92.55% editor-core / 92.57% runtime, 958 JS/TS tests, 209 Flutter plugin + 8 gallery + 1 codegen runtime test, goldens unchanged.
