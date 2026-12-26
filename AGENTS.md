# vbie

Cross-platform animation system (in the spirit of Rive). One shared Rust core computes animation and emits a binary draw list for the Web and Flutter runtimes. P3 and P4 are complete. P6 AI Agent is complete (ADR-0009 and `docs/progress/2026-12-15-p6-results.html`). V2 is complete: all 32 tasks in `docs/ENHANCEMENTS.md` are done (`docs/progress/2026-12-19-v2-enhancements-results.html`); phone fps measurements in ADR-0002 are still pending. P5 work starts when a product needs it.

**Every agent must follow `RULES.md` first** (hard limits, quality bar, workflow, how to talk to the owner). Then read `docs/HANDOFF.md` for the current state, `docs/ROADMAP.md` for every phase and its done criterion, `docs/process/DEVELOPMENT.md` and `docs/process/TESTING.md` for how to change and test each part, and the ADRs in `docs/adr/` before changing the design.

Hard limits (short form, for agents that load only this file; the full list is in `RULES.md` §2):
- Commit on the current branch with the repo-local git identity (the owner's GitHub noreply address). Stage files explicitly. `git pull --no-rebase` before you start and before you push. Push to `origin` only when the owner asks; never force-push or rewrite pushed history.
- Never edit generated files or goldens by hand; regenerate them with their tools.
- Never kill a process you did not start, never touch anything outside this repo except temp folders, never commit secrets. `.sdd/` and `.superpowers/` are working folders; never commit them.
- Reply to the owner in Vietnamese; code, commits and docs stay in English.

## Repo map

- `spec/registry.json` - format v1 registry, the single source of truth. Edit it, then `cargo run -p vbie-codegen` in `core/`; never edit generated files.
- `spec/icons.json` - the ready-made icons, shared by the editor's Icons dialog and the agent's `place_icon` tool.
- `core/` - Rust workspace (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`, `vbie-raster` reference renderer, `vbie-editor-core`, `vbie-editor-wasm`, `vbie-ffi`, `vbie-wasm`, `vbie-cli`) and `core/tools/codegen` (`vbie-codegen`). See `core/AGENTS.md`.
- `fixtures/` - sample `.vbie.json` files and golden draw lists in `fixtures/golden/<name>/{t,s}{0000,0250,0500,1000}.{bin,txt}` (`t` = fresh instance, `s` = one instance in sequence); rewrite them only with `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test golden`, never by hand. `fixtures/golden-img/<name>/t####.png` are the `vbie-raster` image goldens (`VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-raster --test golden_img`); see `fixtures/README.md`. `fixtures/scenarios/<name>.json` are scripted state-machine interactions (pointer, inputs, advance, expected events); their per-step goldens are `fixtures/golden-scenario/<name>/NN.{bin,txt,png}`, written by `VBIE_UPDATE_GOLDEN=1 cargo test -p vbie-runtime --test scenario` (`.bin`/`.txt`) and `-p vbie-raster --test golden_img` (`.png`), and matched byte for byte by the TS and Dart runtimes.
- `runtimes/web` (`@vbie/web`), `runtimes/react` (`@vbie/react`), `runtimes/flutter` (`vbie_flutter`).
- `editor/` (`@vbie/editor`) - Figma-like web editor (Vite + React 19); thin shell over `vbie-editor-wasm`. See `editor/AGENTS.md`.
- `examples/` - web and Flutter galleries; web: a dropdown of every file in `fixtures/` (Vite `import.meta.glob`); Flutter: a list page of the owner's own `assets/animations/*.vbie`, a tap opens a page that shows only the animation, with the state machine named in `stateMachineFor` (`lib/fixtures.dart`); `gato_input_password` opens a login demo instead (`lib/gato_login_page.dart`). The web gallery also has a state machine field (`Button` for `button*` fixtures, empty plays the first animation) and an event log.
- `scripts/` - WASM / Android / iOS build scripts; `check-ffi-keepalive.sh` (SPM keep-alive table lists every C function); `check-forward-compat.sh` (builds the pre-P3 `vbie-cli` and checks it still validates and dumps the button files the same way: interaction content stays skippable).
- `docs/adr/` - architecture decision records.

## Layer rules

- Dependencies only point down: `vbie-format` -> `vbie-schema`; `vbie-runtime` -> `vbie-draw`, `vbie-format`, `vbie-schema`; `vbie-raster` -> `vbie-draw`; `vbie-ffi` -> `vbie-runtime`, `vbie-format`, `vbie-draw`; `vbie-cli` -> `vbie-runtime`, `vbie-format`, `vbie-draw`, `vbie-raster`, `vbie-editor-core` (for `import-svg`); `vbie-wasm` -> `vbie-runtime`, `vbie-draw`; `vbie-editor-core` -> `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`, `vbie-raster` (`render_frame`), `usvg` (SVG import, default features off), `schemars` (`command_schema`); `vbie-editor-wasm` -> `vbie-editor-core`. No runtime crate depends on an editor crate: `cargo tree -i vbie-editor-core --workspace -e normal` lists only `vbie-editor-core`, `vbie-editor-wasm` and `vbie-cli`. `vbie-draw` and `vbie-format` do not depend on each other.
- `#![forbid(unsafe_code)]` in every crate except `vbie-ffi`; each `unsafe` block there carries a `// SAFETY:` comment.
- No panic across the FFI boundary: every `extern "C"` function wraps `std::panic::catch_unwind`.
- Core errors are `thiserror` enums; no `unwrap()` / `expect()` outside tests.
- Draw list: little-endian, no padding, one FFI/WASM call per frame.
- One concept per module; split files beyond ~400 lines.
- Core line coverage (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`, `vbie-raster`, `vbie-editor-core`) must stay at or above 90%, in aggregate and for `vbie-editor-core` and `vbie-runtime` each on its own.

## Commands

```bash
# Rust (run in core/); toolchain is pinned in rust-toolchain.toml
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --package vbie-raster --package vbie-editor-core --fail-under-lines 90
cargo llvm-cov -p vbie-editor-core --fail-under-lines 90
cargo llvm-cov -p vbie-runtime --fail-under-lines 90

# CLI (run in core/)
cargo run -p vbie-cli -- validate <file>
cargo run -p vbie-cli -- convert <in> <out.vbie|out.vbie.json>
cargo run -p vbie-cli -- dump <file> --time <s> [--size WxH]
cargo run -p vbie-cli -- render-png <file> --time <s> --size WxH --out <png>
cargo run -p vbie-cli -- import-svg <in.svg> <out.vbie.json>
```

```bash
# Web (Node 24, pnpm 11.5.1; run in repo root)
scripts/build-wasm.sh
scripts/build-editor-wasm.sh
pnpm -r test
pnpm --filter @vbie/editor dev|test|build
pnpm --filter @vbie/editor exec tsc --noEmit
pnpm --filter @vbie/editor lint
pnpm --filter @vbie/editor test:e2e    # production build in the installed Google Chrome
pnpm --filter web-gallery dev          # gallery with the fixture dropdown
pnpm --filter web-gallery build

# Flutter (3.47.2 via .fvmrc)
cd runtimes/flutter && VBIE_FFI_LIB=<libvbie_ffi.dylib|so> fvm flutter test && fvm dart analyze --fatal-infos
cd examples/flutter-gallery && fvm flutter test && fvm dart analyze && fvm flutter build ios --simulator --debug
```

## PR review checklist

- Layer rules above hold; no new upward or sideways dependency.
- No `unwrap` / `expect` / panic path reachable from untrusted input (JSON, draw list bytes, `dt`).
- Edge cases covered: abnormal `dt`, zero-size view/artboard, malformed JSON, odd keyframes, lost path cache.
- Lints clean: clippy `-D warnings`, `cargo fmt --check`, `eslint`, `tsc --noEmit`, `dart analyze --fatal-infos`.
- Coverage threshold met; golden files updated only on purpose.
- PR is at most ~400 changed lines, excluding generated code and golden files.
- Behavior or format change is recorded in an ADR.
- Registry change = edit `spec/registry.json` + run codegen; never renumber.
