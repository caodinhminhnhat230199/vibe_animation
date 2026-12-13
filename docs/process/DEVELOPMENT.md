# Development guide

How to make each kind of change in vbie, step by step. The rules in `/RULES.md` always apply. Testing details are in `TESTING.md`, and the task loop (plan → implement → review → fix) is in `README.md`.

## 0. Before every session

```bash
git status && git log --oneline -5      # resume from what is committed; never discard work you did not create
scripts/doctor.sh                       # tools at pinned versions (--install adds missing cargo tools)
scripts/install-hooks.sh                # once per clone: pre-commit guard (goldens, generated files, working folders, fmt)
pnpm install                            # after a pull or a lockfile change
scripts/build-wasm.sh && scripts/build-editor-wasm.sh   # after any Rust change the web side loads
scripts/check-all.sh --quick            # baseline must be green before you start
```

If the baseline is red, stop. Find out why (`git log`, the ledger in `.sdd/<plan>/progress.md`) before you change anything.

## 1. Pick up the next task

1. Find the current plan in `docs/HANDOFF.md`. Its working folder is `.sdd/<plan>/`. If that folder is missing, create it with `scripts/sdd/new-plan.sh <plan.md>`.
2. Read `.sdd/<plan>/progress.md` (the ledger): the rulings, then the last entries. The next task is the first one not marked `complete`.
3. Read `shared-contracts.md` and `task-N-brief.md`. Rulings in the ledger override the brief.
4. Implement it, following `implementer.md`. To hand the task to another agent session, `scripts/sdd/prompt.sh implement <plan> N` prints a ready-made prompt.

## 2. Recipes by kind of change

### 2.1 Core behaviour (`vbie-runtime`, `vbie-draw`, `vbie-format`)
1. Write the failing test first, as an integration test in `core/crates/<crate>/tests/` or a sibling `*_tests.rs` module, and watch it fail.
2. Implement. There is no `unwrap`/`expect`, and every input from files, FFI, pointers or `dt` is bounded.
3. `cargo test -p <crate>`, then `cargo test --workspace`.
4. If draw-list output changes **on purpose**, regenerate the goldens with their tool (TESTING §3), read the `.txt` diff, and write a ruling that says why. If it changes by accident, the change is a bug.
5. Check the other runtimes still agree: `pnpm --filter @vbie/web test`, and Flutter with `VBIE_FFI_LIB`.

### 2.2 Format / registry (`spec/registry.json`)
1. Add types and properties in the right key range. **Never renumber or reuse a key.** Set `since` to the version that introduces them.
2. `cd core && cargo run -p vbie-codegen`. This regenerates `vbie-schema`, `runtimes/web/src/generated`, and `runtimes/flutter/lib/src/generated`. Commit them together with the registry change.
3. Follow the compatibility rules in ADR-0003 and ADR-0007: content-stamped version, `minRuntime`, skippable groups and their `since`.
4. Add reader and writer tests (`vbie-format/tests/{json,binary,check}.rs`), then run `scripts/check-forward-compat.sh`.
5. Record the format change in an ADR.

### 2.3 Draw-list opcode
1. Change `vbie-draw` (encoder, decoder, debug text) and the contract golden (`vbie-draw/tests/contract.rs`).
2. Update every replayer in the same change:
   - `vbie-raster` (reference)
   - `runtimes/web/src/render/{decode,replay}.ts`
   - `runtimes/flutter` (walker and painter)
3. Update ADR-0004 (replay rules). Add conformance fixtures and image goldens. A tolerance override needs a measured anti-aliasing reason (`fixtures/README.md`).
4. Old replayers reject unknown opcodes, so the file must raise `minRuntime`.

### 2.4 Editor command (`vbie-editor-core`)
1. Add the variant to `Command` (serde `op` tag, `deny_unknown_fields`), the resolution, and the expansion into primitive commands.
2. Write a test with the `ok()` pattern: one apply is **one undo step**, undo restores the `Document` exactly, and redo reapplies. Add an error test for each error code.
3. Mirror it in `editor/src/core/types.ts`, plus the `EditorCore` method if needed. `command_schema` updates on its own; check that the description text contains no developer notes.
4. Commands are the API of the future AI agent. Put behaviour here, not in TypeScript.

### 2.5 Editor UI (`editor/`)
1. Read the interaction rules in `editor/AGENTS.md` first:
   - mutations go through `edit()`;
   - gestures go through `LiveEdit`;
   - the drag gate;
   - the editable-target guard;
   - the `editing` invariant;
   - selects blur after change;
   - typed drafts latch;
   - `Tool.finish()`.
2. Put the logic in pure modules (`*.ts`) with Vitest tests. Components get jsdom tests (`// @vitest-environment jsdom` plus Testing Library) only where they hold logic.
3. List every exit path of a gesture and test each one: up, cancel, blur, a second pointer, lost capture, unmount, Esc.
4. Check it by hand in a browser (TESTING §6) and save screenshots for the progress page.

### 2.6 Runtime API (Web / React / Flutter, FFI, WASM)
1. A new core API goes through the C ABI (`vbie-ffi`) and through WASM (`vbie-wasm`).
   - FFI functions use `catch_unwind`, carry a `// SAFETY:` comment, and accept null or invalid input.
   - Regenerate the header: `cd core/crates/vbie-ffi && cbindgen --config cbindgen.toml --output include/vbie.h`.
   - Add the new symbol to the keep-alive table, then run `scripts/check-ffi-keepalive.sh`.
2. Implement it on **every** runtime in the same task or the next one. Check parity on all of these:
   - names
   - pointer rules
   - pause behaviour
   - event delivery and error isolation
   - the pre-load queue
   - warnings
3. Update each runtime's `AGENTS.md` and the parity notes in the ADR.

### 2.7 New fixture, golden or scenario
1. Build fixtures from a **command script** where possible: see `vbie-editor-core/tests/*.commands.json` and the test that runs it, which compares byte-for-byte with the committed file. Validate with `cargo run -p vbie-cli -- validate <file>`.
2. Generate goldens with their tools (TESTING §3). Never write them by hand.
3. The TS and Dart suites have count tripwires. Bump them on purpose when you add a fixture.
4. Scenarios live in `fixtures/scenarios/<name>.json`. All runners pick them up on their own; the schema is in `fixtures/README.md`.

### 2.8 Dependencies
- Use exact versions only, published at least two weeks ago. Check that the version exists (`cargo search`, `npm view`).
- After the change, read the lockfile diff and confirm that every new crate or package is also at least two weeks old.
- Prefer no new dependency: the standard library, an existing dependency, or a few lines of code.

## 3. Debugging tools

| Need | Tool |
|---|---|
| See what the core draws | `cargo run -p vbie-cli -- dump <file> --time 0.5` (debug text of the draw list) |
| See it as an image | `cargo run -p vbie-cli -- render-png <file> --time 0.5 --size 400x400 --out /tmp/x.png` |
| Check a file | `cargo run -p vbie-cli -- validate <file>` |
| Convert JSON ⇄ binary | `cargo run -p vbie-cli -- convert in.vbie.json out.vbie` |
| SVG → document | `cargo run -p vbie-cli -- import-svg in.svg out.vbie.json` |
| Compare a golden change | read `fixtures/golden*/<name>/*.txt` in `git diff` |
| Play files and state machines | `pnpm --filter web-gallery dev`, or `cd examples/flutter-gallery && fvm flutter run` |
| Editor | `pnpm --filter @vbie/editor dev` |
| AI-side views of a document | `Editor::summary()`, `render_frame`, `command_schema` (editor-core / WASM) |

## 4. Definition of done (every task)

- [ ] The tests named in the brief exist, with exact values; RED then GREEN is recorded in the report.
- [ ] `scripts/check-all.sh` passes. Every test runs, nothing is skipped, and no test was weakened to pass.
- [ ] Goldens are unchanged, or regenerated on purpose with a ruling.
- [ ] Files stay at about 400 lines or fewer, and the diff at about 400 lines (generated code, goldens and lockfiles excluded), or the overrun is explained.
- [ ] The `AGENTS.md` and ADR text that the change affects is updated.
- [ ] Commits are conventional and scoped. The report is written, an independent review is done, and fixes are committed.
- [ ] The ledger and the progress page are updated and committed. The working tree is clean.
