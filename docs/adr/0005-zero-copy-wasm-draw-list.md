# ADR-0005: Zero-copy WASM draw list

Status: Accepted

## Context

P0 returned the draw list from `vbie-wasm` as a `Vec<u8>`, which wasm-bindgen copies into a new JS `Uint8Array` every frame. With 50 players that copy and its garbage were part of the measured ~31 fps (ADR-0002).

## Decision

`WasmInstance.draw(width, height, fit)` encodes the frame into the instance's own buffer and returns its length; `draw_list_ptr()` returns the buffer's address in WASM linear memory (`as_ptr() as usize`, safe Rust). JS builds `new Uint8Array(memory.buffer, ptr, len)` (`drawListView` in `bridge/wasm.ts`), with `memory` taken from the `InitOutput` of `init`. This is shared-contracts Call 10.

Rules:

- The view is valid only until the next call into WASM. That call may overwrite the buffer, or grow memory, which detaches the old `memory.buffer`. `drawListView` reads `memory.buffer` after `draw`, and callers never keep the view.
- `decode` copies everything out of its input before returning, image bytes included (they are decoded asynchronously later). Nothing downstream holds a reference into WASM memory.

## Rejected

- `js_sys::Uint8Array::view`: needs `unsafe` and has the same lifetime rule.
- Returning `Vec<u8>`: the per-frame copy this ADR removes.

## Consequences

`vbie-wasm` keeps `#![forbid(unsafe_code)]`; no exception to the workspace lint is needed. The ticker (`player/ticker.ts`) is the other P0 debt fix: one rAF loop for every player instead of one per player.
