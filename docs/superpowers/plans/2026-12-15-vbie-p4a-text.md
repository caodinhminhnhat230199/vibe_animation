# vbie P4a — Text: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or executing-plans to implement this plan task-by-task.
>
> **Executor note.** Read **Global Constraints** and **Calls** alongside your task brief.

**Goal:** Support embedded fonts and rich styled/wrapped/animated text end to end: `FontAsset`, `Text`, and `TextRun` in format v1.2 (non-skippable `text` group `500–599`, raising `minRuntime` to `1.2`), pure-Rust shaping/wrapping/alignment/glyph-outline emission in `vbie-runtime` (using `rustybuzz` + `ttf-parser`, zero changes needed to draw list opcodes), `setText`/`getText` runtime API across Rust, FFI, WASM, `@vbie/web`, `@vbie/react`, and `vbie_flutter`, editor `Text (T)` tool and inspector in `@vbie/editor`, `fixtures/text.vbie.json` conformance across 3 runtimes, measured binary size report, and `ADR-0008`.

**Architecture:** `vbie-runtime` parses `FontAsset` fonts once into bounded font records, shapes `TextRun` spans per `Text` node with `rustybuzz::shape`, wraps lines (explicit `\n` and word-wrap when `wrap == Wrap` and `width > 0`), aligns horizontal lines (`left`, `center`, `right`), converts quadratic TrueType curves to exact cubic Beziers in Y-down coordinates, and emits standard `DEFINE_PATH`/`UPDATE_PATH`/`FILL_SOLID` (plus `CLIP_PATH` when `overflow == Clip`). Thus `vbie-draw`, `vbie-raster`, `@vbie/web` replay, and `vbie_flutter` replay render every glyph identically without a single platform text API difference.

**Tech Stack:** Rust 1.100.1 (`ttf-parser = "=0.25.1"`, `rustybuzz = "=0.20.1"` in `vbie-runtime`), TypeScript 5.9, React 19.3.1, Vite 7.3.8, Vitest 3.2.7, Flutter 3.47.2 (`fvm`).

**Spec:** `docs/superpowers/specs/2026-12-15-vbie-p4-design.md`. Builds on ADR-0003, ADR-0004, ADR-0006, and ADR-0007.

---

## Global Constraints

- Work on branch `feat/p4-text-rig`. **Local commits only** — never push to `origin`, never switch branches, never commit `.sdd/` or `.superpowers/`. Stage files explicitly.
- Prefix commands with:
  `export PATH="/Users/nhat.cao/.nvm/versions/node/v24.11.0/bin:/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"`
- Lint & safety: `#![forbid(unsafe_code)]` everywhere except `vbie-ffi`; `clippy --all-targets -- -D warnings` (`unwrap_used`/`expect_used` denied outside tests); `cargo fmt --check`; `thiserror` error enums; zero panic paths from malformed font bytes, oversized strings, or hostile JSON/binary inputs.
- Line coverage ≥ 90% in aggregate (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`, `vbie-raster`, `vbie-editor-core`) and individually for `vbie-editor-core` and `vbie-runtime`.
- Layer rules (`AGENTS.md`): `vbie-draw` and `vbie-format` stay independent; `ttf-parser` and `rustybuzz` are added **only** to `vbie-runtime` (and `vbie-editor-core` reads fonts indirectly or parses via `vbie_runtime` helper — do not bloat `vbie-format` or `vbie-draw` with font deps!); no runtime crate depends on `vbie-editor-core`.
- Run `scripts/build-wasm.sh` / `scripts/build-editor-wasm.sh` / `cargo build -p vbie-ffi` when Rust changes, and pass `scripts/check-all.sh` (`check-all: ok`) before marking each task complete. Existing goldens stay byte-identical; only Task 5 creates `fixtures/golden/text/*` and `fixtures/golden-img/text/*` (`VBIE_UPDATE_GOLDEN=1`).
- Keep changes ≤ ~400 non-generated lines per task and files ≤ ~400 lines.
- After completing and independently reviewing each task (`scripts/sdd/mkdiff.sh` + `docs/process/reviewer.md`), update `.sdd/2026-12-15-vbie-p4a-text/progress.md` and `docs/progress/2026-12-15-p4-progress.html`.

---

## Calls (decisions this plan makes)

1. **Registry keys `500..599` (non-skippable `since: "1.2"`):** Move `[500, 599]` in `spec/registry.json` from `reserved` into `groups` (`{ "name": "text", "range": [500, 599], "since": "1.2" }`, `skippable` false), bump `format` to `{ "major": 1, "minor": 2 }`, and update `vbie-format` version guard to accept major `1` minor `<= 2` (reject `1.3`). Add enums `TextAlign` (`left=0, center=1, right=2`), `TextWrap` (`noWrap=0, wrap=1`), `TextOverflow` (`visible=0, clip=1`), types `500 FontAsset`, `501 Text`, `502 TextRun`, and properties `500..507`. Any document containing a `FontAsset`, `Text`, or `TextRun` gets `version: 1.2, minRuntime: 1.2` cleanly, while `1.0`/`1.1` files remain unchanged.
2. **Coordinate convention for `Text`:** Just like `Rect` and `Ellipse` vs top-left positioning in `Artboard`/`Group` (`x`, `y` is origin center for Rect? Wait — in `vbie`, `Text` `(x, y)` is the local origin of its `[0, 0, width, height]` layout box shifted by `(originX, originY)`! Let's follow `Image`/`Rect` conventions consistently: check `build/scene.rs`! Wait: `Rect`/`Ellipse` are centered around `(-w/2, -h/2)` to `(+w/2, +h/2)` while `Image` draws `(0 - w/2, 0 - h/2, w, h)` so `bounds` center is `(x, y)` and top-left is `(x - w/2, y - h/2)`!). Putting `Text`'s local layout box at `[-width/2 .. +width/2] × [-height/2 .. +height/2]` matches `Rect`, `Ellipse`, `Image`, `DesignPanel` (`X`/`Y`/`W`/`H`), rotation about center, and `hit::shape_bounds` with zero coordinate impedance mismatch! If `width <= 0`, auto-width expands from `x = -natural_width/2` (for center-based transform consistency) or aligns within `width` when `width > 0`. Actually, putting top-left of text box at `(-width/2, -height/2)` when `width > 0 && height > 0` makes `Text` work identically to `Rect`/`Image` in `hit.rs`, `DesignPanel` X/Y/W/H, `setSize`, and resize handles!
3. **Typography baselines & quadratic-to-cubic outlines:** Scale font units by `scale = fontSize / units_per_em`. Baseline `y` of line `i` starts at `box_top + ascender * scale + i * (line_em * lineHeight)` (using normalized `ascender / units_per_em * fontSize` or proportional scaling so line 0 sits cleanly inside the top of `[box_top, box_top + height]`). TrueType quadratic Bezier `(p0, q, p1)` elevates cleanly to cubic `(p0, p0 + 2/3*(q - p0), p1 + 2/3*(q - p1), p1)`. Fill paths use `FillRule::NonZero` (standard OpenType winding).
4. **Embedded font license:** Use Apache-2.0 `Roboto-Regular.ttf` (bundled inside local FVM Flutter SDK, `168 KB`), stored at `fixtures/fonts/Roboto-Regular.ttf` (with Apache-2.0 `LICENSE.txt`) and `editor/src/assets/Roboto-Regular.ttf`. Notice in `examples/web-gallery` or `flutter-gallery`: only `.vbie` / `.vbie.json` fixtures live at top level of `fixtures/`, so putting the font inside `fixtures/fonts/` keeps fixture listing clean!
5. **Dynamic text runtime API:** `setText(runName, value)` updates matching `TextRun`s by `name` (empty `runName` matches none). `getText(runName)` returns the current string of the first matching `TextRun`. Pre-load calls queue cleanly in React (`@vbie/react`) and Flutter (`vbie_flutter`) matching `setBool`/`setNumber`/`fireTrigger`. `reset()` restores the file's original `TextRun.text` values.
6. **Zero draw-list opcode churn:** P4a emits standard `DEFINE_PATH`/`UPDATE_PATH`/`FREE_PATH`/`FILL_SOLID`/`CLIP_PATH`, preserving draw list v1.1 wire compatibility (`minRuntime: 1.2` sits at format layer).

---

### Task 1: Format v1.2 Registry, Codegen & Version Check (`text` group `500–599`)

**Files:**
- Modify: `spec/registry.json`, `core/tools/codegen/src/registry.rs`, `core/crates/vbie-format/src/version.rs` (or wherever max minor is checked), `core/crates/vbie-format/tests/{json,binary}.rs`, `runtimes/web/test/schema.test.ts`, `runtimes/flutter/test/schema_test.dart`
- Regenerate: `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`

- [ ] Add `text` group (`500..599`, `since: "1.2"`, non-skippable), `TextAlign`, `TextWrap`, `TextOverflow`, types `FontAsset (500)`, `Text (501)`, `TextRun (502)`, properties `500..507`, and widened owners/targets to `spec/registry.json`; bump format version to `1.2`.
- [ ] Run `cd core && cargo run -p vbie-codegen`, update `codegen/src/registry.rs` counts test and `vbie-format` supported minor `1.2` (`1.3` rejected as `UnsupportedVersion`).
- [ ] Add Rust JSON/binary round-trip + `minRuntime: 1.2` tests, TS `schema.test.ts` test, and Dart `schema_test.dart` test.
- [ ] Pass `scripts/check-all.sh`, commit locally, review until `Approved`, update progress page.

---

### Task 2: Pure-Rust Text Shaping, Wrapping, Alignment & Glyph Outlines (`vbie-runtime/src/text/`)

**Files:**
- Modify: `core/crates/vbie-runtime/Cargo.toml`, `core/crates/vbie-runtime/src/lib.rs`
- Create: `fixtures/fonts/Roboto-Regular.ttf`, `fixtures/fonts/LICENSE.txt`, `core/crates/vbie-runtime/src/text/{mod.rs,layout.rs,outline.rs}`, `core/crates/vbie-runtime/tests/text_unit.rs`

- [ ] Copy Apache-2.0 `Roboto-Regular.ttf` + Apache-2.0 `LICENSE.txt` into `fixtures/fonts/`.
- [ ] Add `ttf-parser = "=0.25.1"` and `rustybuzz = "=0.20.1"` to `core/crates/vbie-runtime/Cargo.toml`.
- [ ] Implement bounded font cache, `rustybuzz` shaping, `\n` + word/char wrapping, `left`/`center`/`right` alignment, `lineHeight`/`letterSpacing`, Y-down cubic glyph outline extraction, and hostile-input bounds.
- [ ] Add comprehensive unit tests (Latin, Vietnamese diacritics, align, wrap, spacing, corrupt font bytes, oversized input budgets). Pass `scripts/check-all.sh`, commit, review, update progress page.

---

### Task 3: Scene Integration, Animation, Overflow Clip, Hit-Test & `setText`/`getText` (`vbie-runtime`)

**Files:**
- Modify/Create inside `core/crates/vbie-runtime/src/`: `model/scene.rs` (or `model/text.rs`), `build/scene.rs`, `anim/...`, `emit.rs`, `emit/text.rs`, `hit.rs`, `instance.rs`, `lib.rs`
- Create: `core/crates/vbie-runtime/tests/text_scene.rs`

- [ ] Build `FontAsset`, `Text`, `TextRun` into `Scene`, wire keyframed `x/y/rotation/scale/opacity/lineHeight/letterSpacing/fontSize/color` and `Listener` targeting on `Text`.
- [ ] Emit glyph paths per visible run cleanly (`DEFINE_PATH`/`UPDATE_PATH`/`FREE_PATH` + `FILL_SOLID`, with `TextOverflow::Clip` emitting local `CLIP_PATH`), and add `Text` box bounds in `hit.rs`.
- [ ] Add `Instance::set_text(&mut self, run_name: &str, value: &str) -> bool`, `Instance::get_text(&self, run_name: &str) -> Option<&str>`, `Instance::text_runs(&self) -> Vec<(&str, &str)>`, reset restoration, and tests.
- [ ] Pass `scripts/check-all.sh`, commit, review, update progress page.

---

### Task 4: FFI, WASM, `@vbie/web`, `@vbie/react`, and `vbie_flutter` Text APIs

**Files:**
- Modify: `core/crates/vbie-ffi/src/lib.rs`, `core/crates/vbie-ffi/include/vbie.h`, `runtimes/flutter/ios/vbie_flutter/Sources/vbie_flutter/vbie_flutter.c`, `core/crates/vbie-wasm/src/lib.rs`
- Modify: `runtimes/web/src/api/{instance.ts,player.ts}`, `runtimes/react/src/...`, `runtimes/flutter/lib/src/...`
- Tests in `vbie-ffi/tests/abi.rs`, `runtimes/web/test/`, `runtimes/react/test/`, `runtimes/flutter/test/`

- [ ] Expose `vbie_set_text` / `vbie_get_text` in `vbie-ffi` (`catch_unwind`, regenerated `vbie.h`, `vbie_flutter.c` keep-alive) and `set_text` / `get_text` in `vbie-wasm`.
- [ ] Expose `setText(name, value)` and `getText(name)` on `@vbie/web`, `@vbie/react` (`VbieHandle` + pre-load queue), and `vbie_flutter` (`VbieController` + pre-load queue), with tests across all bindings.
- [ ] Pass `scripts/check-all.sh`, commit, review, update progress page.

---

### Task 5: Canonical `fixtures/text.vbie.json`, Goldens, 3-Runtime Conformance & Binary Size Measurement

**Files:**
- Create: `fixtures/text.vbie.json`, `fixtures/golden/text/*`, `fixtures/golden-img/text/*`
- Modify: `core/crates/vbie-runtime/tests/golden.rs`, `core/crates/vbie-raster/tests/golden_img.rs`, `runtimes/web/test/conformance.test.ts`, `runtimes/flutter/test/conformance_test.dart`, `scripts/check-forward-compat.sh`

- [ ] Author `fixtures/text.vbie.json` embedding `Roboto-Regular.ttf` (multi-run styled text, left/center/right align, word wrap, clip overflow, Vietnamese diacritics, animated size/color/letterSpacing).
- [ ] Generate ONLY `text` draw-list & PNG goldens (`VBIE_UPDATE_GOLDEN=1`), visually inspect `t0000`/`t0500`/`t1000` PNGs, register `text` conformance on Rust, Web, Flutter (including negative test), verify pre-P3 CLI rejects `fixtures/text.vbie.json` (`UnsupportedVersion`), and measure WASM/FFI binary size impact.
- [ ] Pass `scripts/check-all.sh`, commit (`VBIE_GOLDEN_OK=1`), review, update progress page.

---

### Task 6: Editor Core Text Commands & Queries (`vbie-editor-core` + `vbie-editor-wasm` + TS Bridge)

**Files:**
- Modify/Create in `core/crates/vbie-editor-core/src/`: `command.rs`, `compound.rs`, `resolve.rs`, `query.rs`, `transform.rs`, `keyframe.rs`, `sm_edit.rs`, `lib.rs` (or `text.rs`), plus `core/crates/vbie-editor-wasm/src/lib.rs`
- Modify: `editor/src/core/{types.ts,editor-core.ts}` and tests in `core/crates/vbie-editor-core/tests/` & `editor/test/editor-core.test.ts`

- [ ] Add `addFont` and `addText` compound commands, `query: "fonts"` and `query: "text"`, full `Text` support in `tree`/`bounds`/`hitTest`/`inRect`/`transform`/`setSize`/`props`/`keyed`/`delete`, rebuild `vbie-editor-wasm`, mirror TS types.
- [ ] Pass `scripts/check-all.sh`, commit, review, update progress page.

---

### Task 7: `@vbie/editor` Text Tool (`T`) & `TextSection` Inspector

**Files:**
- Copy: `fixtures/fonts/Roboto-Regular.ttf` → `editor/src/assets/Roboto-Regular.ttf`
- Create: `editor/src/tools/text.ts`, `editor/src/panels/TextSection.tsx`, `editor/test/{text-tool.test.ts,text-section.test.tsx}`
- Modify: `editor/src/app/{Toolbar.tsx,App.tsx,theme.css}`, `editor/src/panels/DesignPanel.tsx`, `editor/src/store/ui.ts`

- [ ] Add `Text (T)` tool in `Toolbar` + `tools/text.ts` (drag box or click creates Text node + embedded Roboto font once per doc, selects it, switches to Move tool cleanly on finish/Esc).
- [ ] Add `TextSection` in `DesignPanel` (run text `<textarea>`, run name input, font selector + `.ttf/.otf` import, fontSize/color/lineHeight/letterSpacing with ◆ keyframe toggles in Animate mode, align/wrap/overflow selectors, add/remove TextRun).
- [ ] Pass `scripts/check-all.sh`, commit, review, update progress page.

---

### Task 8: P4a Walkthrough, iOS Rebuild, Screenshots, `ADR-0008` & P4b Hand-off

**Files:**
- Create: `docs/progress/img/p4a-{editor-text,gallery-web,gallery-flutter}.png`, `docs/adr/0008-text-and-rig.md`
- Modify: `AGENTS.md`, `core/AGENTS.md`, `editor/AGENTS.md`, `docs/ROADMAP.md`, `docs/HANDOFF.md`, `docs/progress/2026-12-15-p4-progress.html`

- [ ] Headless Chrome walkthrough in `@vbie/editor` (`Text (T)`, multi-run edit, wrap/align, Animate keyframes, export `.vbie`, validate `1.2`, open in `web-gallery`). Rebuild `VbieFFI.xcframework` (`scripts/build-ios.sh`), capture `text.vbie.json` on iOS Simulator (`p4a-gallery-flutter.png`), visually inspect all 3 PNGs.
- [ ] Write `docs/adr/0008-text-and-rig.md` (`Status: Accepted (P4a)` with measured WASM/FFI binary sizes), update docs/ROADMAP/HANDOFF/progress HTML, archive P4a ledger to `docs/process/ledgers/`, pass `scripts/check-all.sh`, commit, get independent review `Approved`, and hand back cleanly via `enter_plan_mode` to immediately start **P4b — Bones & Skin**.
