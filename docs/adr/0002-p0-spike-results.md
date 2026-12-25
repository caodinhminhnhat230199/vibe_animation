# ADR-0002: P0 spike results

Status: Proposed — awaiting device measurements

## Context

ADR-0001 chose a shared Rust core and a binary draw list replayed by Web and Flutter runtimes. The P0 spike checks two claims: the same file behaves the same on React and Flutter, and a single view reaches 120 fps on a ProMotion iPhone. Tasks 1–9 are done. Real-device measurement (Task 10) needs a person with the hardware, so every device row below is **pending**. Numbers that exist come from simulators, an emulator and a hidden in-app browser, and are **not representative** of device performance.

## Results

### Equivalence (met at draw-list level)

- Golden draw lists `fixtures/golden/bounce/t0000, t0250, t0500, t1000` (`.bin` / `.txt`) are produced by Rust and decoded identically by the TS runtime (vitest) and the Dart runtime (flutter test).
- The C ABI and WASM both reproduce `t0500.bin` byte-for-byte.
- Not yet done: visual side-by-side of web vs Flutter rendering on a device (Task 10 step 4).

### Performance

| Target | Views | avg fps | build p90 | raster p90 | Notes |
|---|---|---|---|---|---|
| iPhone ProMotion (profile) | 1 / 10 / 50 | pending | pending | pending | device |
| Android 90/120 Hz mid-range (profile) | 1 / 10 / 50 | pending | pending | pending | device |
| Chrome desktop | 1 / 10 / 50 | pending | n/a | n/a | visible window |
| Safari iOS | 1 / 10 / 50 | pending | n/a | n/a | device |
| *iOS Simulator, iPhone 12 Pro, iOS 26.3* | 1 | 60 (overlay) | 1.2 ms | 0.9 ms | Not representative. Renders correctly, no symbol errors. 10/50 not run. |
| *Android emulator, software GPU* | 1 | ~30 (overlay) | n/a | n/a | Not representative. Renders correctly, no symbol errors. 10/50 not run. |
| *In-app browser (Claude desktop, Mac), pane hidden* | 1 | 120.5 avg, 107.5 min (8.30 ms/frame) | n/a | n/a | rAF may be throttled; unreliable. Re-measure in visible Chrome/Safari. |
| *same, 50 players* | 50 | ~31 avg, ~29 min (~32 ms/frame) | n/a | n/a | Same caveat. Rendering correct, no console errors. |
| *Host WASM core (`scripts/bench-grid.mjs`, macOS M-series Node 24)* | 1 / 10 / 50 | > 3000 headroom | 0.001 / 0.014 / 0.029 ms (bounce); 0.010 / 0.072 / 0.330 ms (kitchen-sink) | n/a | Headless WASM `advance+draw` only (excludes Canvas2D/GPU raster); 200 frames (`p90` 0.407 ms at 50 `kitchen-sink` views) |

## How to measure

Run the reproducible headless WASM core grid benchmark (measures 1, 10, and 50 concurrent instances of `advance+draw`):

```sh
scripts/build-wasm.sh && node scripts/bench-grid.mjs --frames 300
```

Run each target with 1, 10 and 50 views, let it settle ~10 s, and record the values.

**iPhone / Android (Flutter, profile mode, never debug):**

The Flutter gallery no longer has the fps overlay and the 10 and 50 view grids (removed on 2026-12-25). Check out commit `218587d` to take these measurements.

```sh
scripts/build-ios.sh                      # iPhone
ANDROID_NDK_HOME=/path/to/ndk scripts/build-android.sh   # Android
cd examples/flutter-gallery
fvm flutter run --profile -d <device-id>
```

For the 10 and 50 view grids, add `--dart-define=VBIE_BENCHMARK=10` (or `50`) and optionally `--dart-define=VBIE_BENCHMARK_FIXTURE=kitchen-sink.vbie` (default `bounce.vbie`). The grid discards a 2 s warm-up, samples 10 s of frame timings while the app stays in the foreground (backgrounding restarts the sample), shows the result on screen and prints one `VBIE_BENCHMARK players=<n> fixture=<file> …` line to the `flutter run` log.

Read from the on-screen overlay and the Flutter performance overlay: average fps, **build p90** (UI thread) and **raster p90**. Note the device model, OS version and refresh rate. On Android also confirm the display actually runs at 90/120 Hz (see Problems).

**Web:**

```sh
scripts/build-wasm.sh && pnpm --filter web-gallery build && pnpm --filter web-gallery preview
```

Open the preview URL in a **visible** Chrome desktop window and in Safari on an iPhone (same Wi-Fi). Read average fps, min fps and ms/frame from the on-page overlay. For the grids open `/?benchmark=10` or `/?benchmark=50` (optionally `&fixture=kitchen-sink.vbie.json`). The page uses the same 2 s warm-up and 10 s sample, restarts it while the tab is hidden, and writes the result to the `data-benchmark-result` attribute of its `<output>`. A throttled window still reports a result, so only record runs where the window stayed on screen.

**Visual check:** at the same timestamp, compare box position and rotation on web and Flutter.

## Problems found

- iOS packaging needs `-force_load` on the vendored static xcframework (without it the symbols are dead-stripped; confirmed by a negative control) and `use_frameworks!`.
- Flutter warns the plugin has no Swift Package Manager support — resolved: `Package.swift` added (P1c).
- WASM was built with wasm-opt disabled (binaryen download unavailable offline).
- WASM `draw_list` copies a `Vec<u8>` per frame; Dart decode allocates objects per frame — resolved: zero-copy WASM view (P1c, ADR-0005) and the Dart walker without per-frame objects (P1c).
- Web uses one rAF loop per player; suspect for the 50-player number — resolved: one shared ticker (P1c).
- Android `setHighRefresh` reads `window.decorView.display` before the view is attached and may silently no-op, so 90/120 Hz on Android is unverified. (Fixed in code: the request now uses `Activity.display` and logs whether a mode was applied; still needs on-device confirmation.)
- Debug text rounding differs on exact ties (Rust half-to-even vs Dart/JS); the contract must pin a rounding mode — resolved: pinned in P1a (ADR-0003/0004 debug text).
- The C header comment for `vbie_advance` says "still running" but it returns "frame changed" — resolved: fixed in `vbie.h`.
- CI jobs (rust, web, flutter) are written but have not run on GitHub.
- The Mac had only ~3.7 GiB free disk during the spike.

## Recommendations for P1

1. Share one ticker across players on web. Done (P1c).
2. Zero-copy WASM view of the draw list (needs its own ADR for `unsafe`). Done (P1c, ADR-0005).
3. Dart replay reading `ByteData` directly, no per-frame objects. Done (P1c).
4. Pin the debug-text rounding mode in the contract. Done (P1a).
5. Fix the Android display-mode call (use the attached view's display). Done in code, needs device confirmation.
6. Add Swift Package Manager support to the plugin. Done (P1c).
7. Run CI on GitHub and fix what breaks.
8. Define a binary `.vbie` file format. Done (P1).

## P0 done criteria

- [x] Same file runs the same on React and Flutter — met at draw-list level (goldens); visual comparison pending.
- [ ] 120 fps on iPhone with 1 view — pending device measurement. Pass threshold: 1 view, `--profile`, avg ≥ 115 fps and raster p90 ≤ 8.3 ms over 10 s.
- [x] Repo skeleton, CI, `AGENTS.md`, ADR-0001/0002 — met, except CI has not yet run on GitHub.

## Consequences

- This ADR stays Proposed until the pending rows are filled; then set Status to accepted, or record the failed criterion and the follow-up.
- Simulator, emulator and hidden-browser numbers must not be quoted as performance results.
