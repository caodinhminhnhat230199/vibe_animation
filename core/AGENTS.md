# core

Rust workspace. Layers from lowest to highest; a crate may only depend on crates below it.

0. `vbie-schema` - generated format v1 keys, defaults and enums from `spec/registry.json` (`src/generated.rs`, do not edit); no dependencies.
1. `vbie-draw` - 2D matrix, path, draw-list encoder/decoder, debug text dump. No dependencies on other vbie crates.
2. `vbie-format` - binary + JSON v1 read/write, P0 migration, registry-driven validation; depends on `vbie-schema` only. Independent of `vbie-draw`.
3. `vbie-runtime` - artboard instance, animation player, and the draw-list producer. Depends on `vbie-draw`, `vbie-format` and `vbie-schema`.
4. `vbie-ffi` / `vbie-wasm` - C ABI and WASM bindings over `vbie-runtime`. `vbie-ffi` is the only crate allowed `unsafe`.

Lints are set at workspace level (`unsafe_code = "forbid"`, clippy `unwrap_used` / `expect_used` = deny; allowed in tests via `clippy.toml`). Crates use `[lints] workspace = true`, except `vbie-ffi`, which declares its own `[lints]` with `unsafe_code = "deny"`; each item that contains `unsafe` carries its own `#[allow(unsafe_code)]` (no crate-wide allow).
