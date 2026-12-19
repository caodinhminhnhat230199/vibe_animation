# vbie-fuzz

Standalone `cargo-fuzz` harness (kept outside `core/Cargo.toml` so stable CI never requires nightly libFuzzer).

## Targets
- `fuzz_binary_read` -> `vbie_format::read_binary`
- `fuzz_json_read` -> `vbie_format::read_json`
- `fuzz_draw_decode` -> `vbie_draw::decode`
- `fuzz_svg_import` -> `vbie_editor_core::svg_commands`

## Running with cargo-fuzz (nightly)
```sh
cd core/fuzz
cargo +nightly fuzz run fuzz_binary_read -- -max_total_time=60
cargo +nightly fuzz run fuzz_json_read -- -max_total_time=60
cargo +nightly fuzz run fuzz_draw_decode -- -max_total_time=60
cargo +nightly fuzz run fuzz_svg_import -- -max_total_time=60
```

`scripts/check-fuzz-smoke.sh` runs each target for 2,000 inputs (10 s cap) from one fixture seed with `nightly-2026-12-01` and `cargo-fuzz 0.13.2`; CI runs it in the `fuzz-smoke` job. `Cargo.lock` pins the harness dependencies.

Deterministic seeded smoke coverage for all four entry points also runs in `core/crates/vbie-editor-core/tests/fuzz_smoke.rs` on every `cargo test --workspace`.
