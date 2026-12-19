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
