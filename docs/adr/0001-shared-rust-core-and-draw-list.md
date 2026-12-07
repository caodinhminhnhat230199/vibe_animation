# ADR-0001: Shared Rust core and draw list contract

Status: accepted (P0 spike)

## Context

We need one animation system on Web and Flutter (and later native platforms) with identical behavior. Re-implementing animation logic per platform would cause drift and multiply test effort.

## Decision

- Animation, document parsing, and drawing-command generation live in a single Rust core, compiled to WASM for the Web and to a C ABI library for Flutter.
- The contract between the core and each platform is the binary **draw list**: little-endian, unpadded commands (`DEFINE_PATH`, `SAVE`, `RESTORE`, `TRANSFORM`, `FILL_SOLID`). Platforms only decode and replay it on their canvas; they hold no animation logic.
- One FFI/WASM call per frame returns the draw list. A text debug dump of the draw list is the shared golden-test format across Rust, TS and Dart.
- The P0 file format and draw list (version 0.1) are **not frozen**; P1 may change them.

## Consequences

- Behavior is consistent across platforms and testable once, in Rust, via golden files.
- Platform runtimes stay thin, but pay a per-frame decode cost; the spike measures it.
- Any draw-list change requires updating every runtime decoder and the goldens in the same effort.
