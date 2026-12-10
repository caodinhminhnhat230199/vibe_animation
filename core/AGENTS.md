# core

Rust workspace. Layers from lowest to highest; a crate may only depend on crates below it.

0. `vbie-schema` - generated format v1 keys, defaults and enums from `spec/registry.json` (`src/generated.rs`, do not edit); no dependencies.
1. `vbie-draw` - draw list v1 encoder/decoder/debug text; 2D matrix and path types. No dependencies on other vbie crates.
2. `vbie-format` - binary + JSON v1 read/write, P0 migration, registry-driven validation; depends on `vbie-schema` only. Independent of `vbie-draw`.
3. `vbie-runtime` - scene graph, geometry and path effects, animation, draw-list emitter. Depends on `vbie-draw`, `vbie-format` and `vbie-schema`.
4. `vbie-raster` - reference renderer: replays a draw list to RGBA with tiny-skia (layers, images via PNG / jpeg-decoder) per the ADR-0004 replay rules; its pixels are the image goldens. Depends on `vbie-draw` only.
5. `vbie-ffi` / `vbie-wasm` / `vbie-cli` - C ABI and WASM bindings and the `vbie` command line tool (`validate`, `convert`, `dump`, `render-png`) over `vbie-runtime`; `vbie-ffi` and `vbie-cli` also use `vbie-format` and `vbie-draw`, `vbie-cli` also `vbie-raster`, `vbie-wasm` uses `vbie-draw`. `vbie-ffi` is the only crate allowed `unsafe`.
6. `vbie-editor-core` - the editor's document, commands, history and queries. Depends on `vbie-format`, `vbie-schema`, `vbie-runtime` and `vbie-draw`; no runtime crate depends on it.
7. `vbie-editor-wasm` - wasm-bindgen bindings over `vbie-editor-core` (JSON commands and queries, zero-copy draw list). Depends on `vbie-editor-core` only.

### vbie-editor-core invariants (adding a command)

- A simple op goes `Command` -> `resolve` (`command.rs`) -> `Resolved` -> `edit::apply`, which returns the exact `Undo` records (flat-list `Insert` / `Remove` / `Prop`). The document is mutated nowhere else.
- A compound op expands into `Resolved` ops in `Editor::apply`, as `transform` does (`transform.rs`).
- Coalescing inside a transaction may drop only in-place `Prop` records (`Undo::prop_key`); any other record moves indices that later records depend on.
- `transform` on an object whose parent is not posed (not in the preview's `nodes()`) leaves it unchanged.
- `editor/src/core/types.ts` mirrors the Command / Query JSON by hand: change both sides together.
- Shared helpers live on `EditDocument` (`doc.rs`): `ancestors`, `children`, `float_or_default`; reuse them.
- Full contracts (Command/Query JSON, errors, APIs): `docs/superpowers/plans/2026-12-09-vbie-p2a-editor-core.md`, sections "Calls" and "Contracts".

`tools/codegen` (`vbie-codegen`) is a build tool outside the layers: it reads `spec/registry.json` and writes `vbie-schema/src/generated.rs` and the TS and Dart schema files. Run it with `cargo run -p vbie-codegen` after every registry edit.

Lints are set at workspace level (`unsafe_code = "forbid"`, clippy `unwrap_used` / `expect_used` = deny; allowed in tests via `clippy.toml`). Crates use `[lints] workspace = true`, except `vbie-ffi`, which declares its own `[lints]` with `unsafe_code = "deny"`; each item that contains `unsafe` carries its own `#[allow(unsafe_code)]` (no crate-wide allow).
