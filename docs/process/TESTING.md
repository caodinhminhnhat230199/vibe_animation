# Testing guide

What we test, where the tests live, and how to run one test quickly. CI and `scripts/check-all.sh` run everything; this file is for the inner loop.

## 1. The layers

| Layer | What it proves | Where |
|---|---|---|
| Rust unit | one module's logic | sibling `*_tests.rs` (`#[cfg(test)] #[path = …] mod tests;`) |
| Rust integration | a crate's public behaviour | `core/crates/<crate>/tests/*.rs` |
| Draw-list goldens | the core's output does not drift | `fixtures/golden/<name>/{t,s}NNNN.{bin,txt}` |
| Image goldens | the reference renderer's pixels | `fixtures/golden-img/<name>/tNNNN.png` |
| Scenario goldens | state machine plus input sequences, step by step | `fixtures/scenarios/*.json` → `fixtures/golden-scenario/<name>/NN.{bin,txt,png}` |
| Conformance (TS, Dart) | web and Flutter decode and replay **byte-identical** draw lists and match the images within tolerance | `runtimes/web/test/{conformance,scenario}.test.ts`, `runtimes/flutter/test/{conformance,scenario,draw_list}_test.dart` |
| Forward compatibility | the pre-P3 CLI still plays new files | `scripts/check-forward-compat.sh` |
| FFI ABI | C entry points accept hostile arguments | `core/crates/vbie-ffi/tests/abi.rs` |
| Editor core | commands are exact one-step undo; queries are exact | `core/crates/vbie-editor-core/tests/*.rs` |
| Editor UI | tools, panels and gestures | `editor/test/*.test.ts[x]` (Vitest; jsdom where `// @vitest-environment jsdom`) |
| Editor in Chrome | mouse, clipboard, file handles, reload, layout, drag cost at 1000 layers | `editor/e2e/*.test.ts` (`playwright-core` with the installed Google Chrome) |
| Runtime APIs | player, React and Flutter widget behaviour | `runtimes/{web,react}/test`, `runtimes/flutter/test`, `examples/flutter-gallery/test` |

## 2. Run one test

```bash
# Rust (in core/)
cargo test -p vbie-runtime --test sm_engine                 # one integration file
cargo test -p vbie-runtime --test sm_engine exit_state      # tests whose name contains "exit_state"
cargo test -p vbie-editor-core --lib                        # unit tests only
cargo test --workspace -q                                   # everything, quiet

# Web / React / editor (repo root)
pnpm --filter @vbie/editor exec vitest run test/select.test.ts
pnpm --filter @vbie/editor exec vitest run -t drag_moves_as_one_transaction
pnpm --filter @vbie/editor test:e2e                          # builds the editor, drives Chrome
pnpm --filter @vbie/web exec vitest run test/scenario.test.ts
pnpm --filter @vbie/react test

# Flutter (needs the FFI library for anything that touches the core)
(cd core && cargo build -p vbie-ffi)                        # debug lib: core/target/debug/libvbie_ffi.dylib (.so on Linux)
cd runtimes/flutter && VBIE_FFI_LIB=$PWD/../../core/target/debug/libvbie_ffi.dylib fvm flutter test test/scenario_test.dart
fvm flutter test --plain-name 'a missing stroke fails'      # by name
```

Rebuild the WASM packages (`scripts/build-wasm.sh`, `scripts/build-editor-wasm.sh`) after any Rust change the web tests load. Rebuild the FFI library before Flutter tests.

## 3. Goldens (only through their tools)

```bash
cd core
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden      # draw-list goldens
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img   # image goldens (also scenario PNGs)
VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test scenario    # scenario .bin/.txt
```

- Run update mode **only** when the output is meant to change. Then read `git diff fixtures` (the `.txt` files show what moved), and write a ruling that says why. Commit with `VBIE_GOLDEN_OK=1 git commit …`, because the pre-commit hook blocks golden changes otherwise.
- New fixtures and scenarios get new golden folders. Existing ones must stay byte-identical unless the ruling covers them.
- Image tolerance defaults to 8/255 per channel and 5‰ of pixels. A per-fixture override in `fixtures/golden-img/overrides.json` needs a measured, documented anti-aliasing reason in `fixtures/README.md`. It must also leave a blank or wrong frame failing; add a negative test that proves it.

## 4. How to write a test here

- **Name tests as behaviour sentences in snake_case**, for example `drag_moves_as_one_transaction` or `a_one_shot_seek_to_its_end_fires_at_most_once`. Dart uses plain sentences.
- **Assert exact values**: ids, coordinates, colors, byte equality, error codes and messages. "Is finite" or "not equal" is only a backstop.
- **Show that the test can fail.** Record RED before the fix. For a regression test of existing behaviour, break the code on purpose for a moment, watch the test fail, then restore it ("mutation check"), and say so in the report.
- **Test every exit path** of a gesture, transaction, or loading flow (see DEVELOPMENT §2.5).
- **Hostile input**: give each budget a test at the limit and just over it. For "it does not blow up", measure peak memory and time in a scratch release build, and put the numbers in the report.
- **No wall-clock assertions in debug builds.** They flake under load. Bound work counts, or time only in release (`#[cfg(not(debug_assertions))]`).
- **Fakes**: React tests use `runtimes/react/test/fake-player.ts`. Web player tests use `player-harness.ts` and `fakes.ts`. Tests that need real behaviour load the real WASM or FFI, and skip **only** when the artifact is missing; CI always builds it.
- Clean up globals in `afterEach` (`vi.unstubAllGlobals()`, `vi.restoreAllMocks()`, `cleanup()`). Flutter tests restore overrides with `addTearDown`.

## 5. Coverage

```bash
cd core
cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90
cargo llvm-cov -p vbie-editor-core --fail-under-lines 90
cargo llvm-cov -p vbie-runtime --fail-under-lines 90
cargo llvm-cov clean --workspace     # if numbers look wrong after experiments (stale profiles)
```

The floor is 90% lines, in aggregate and for each of those crates. Today the figures are about 97.7% aggregate, 96% for editor-core and 98.8% for runtime. Do not lower a threshold, and do not exclude code to pass.

## 6. Manual checks (UI and devices)

`editor/e2e` covers a few core flows in Chrome. On a Mac its clipboard test is skipped, because it overwrites your clipboard; set `VBIE_E2E_CLIPBOARD=1` to run it. Everything else in a browser or on a device is checked by hand. For UI work:

1. Run `pnpm --filter @vbie/editor dev`, or a gallery. Use a free port, and never kill a process you did not start.
2. Drive the change in a real browser with whatever browser tool your agent has, or ask the owner. Check every exit path by hand: release outside the window, alt-tab mid-drag, Esc, undo after each gesture.
3. Keep the window in the foreground. Hidden tabs throttle requestAnimationFrame, so FPS reads near 1 and screenshots mislead.
4. Save 1–3 screenshots to `docs/progress/img/<phase>-<what>.png` and add them to the progress page.
5. Flutter: run `fvm flutter run` in `examples/flutter-gallery` on a simulator. iOS needs `scripts/build-ios.sh` first.

Still owed by hand (not automated anywhere):
- the system clipboard outside Chrome;
- the native file dialogs;
- the macOS colour panel;
- a DPR change;
- real-device fps;
- Impeller.

Record what you checked in the report.

## 7. When a test fails

1. Do not weaken the test, skip it, lower a tolerance, or regenerate a golden to make it pass.
2. Reproduce it alone (§2). Read the `.txt` diff for golden failures.
3. Find the root cause and fix it where all callers route through. If the test itself is wrong, say why in the report, and record a ruling if a contract changes.
4. A flaky test is a bug: fix the cause (timing, shared global state, ordering), and do not rerun until it passes.
