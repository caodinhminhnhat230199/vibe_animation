# ADR-0013 — Incremental editor preview and path memory

Status: Accepted

## Context

Rebuilding the editor's runtime scene during a drag repeated model construction and sent unchanged assets to the replayer. Path measurement also allocated temporary chord and segment buffers, and the Web replayer held the peak number of offscreen canvases indefinitely.

## Decision

For a base pose without constraints or skins, eligible transform and paint edits patch the live instance slots. The editor rebuilds the immutable runtime file before seeking from that patched instance. Name edits invalidate the file used for subsequent runtime lookups while preserving the live pose. Layer-tree metadata sets a separate dirty bit. The Web editor caches its read-only tree snapshot until the bit is set or the document is replaced.

Rolling back a transaction is classified by what it undid, like an edit, so a drag (rollback, then apply on every move) stays on the slot path. The Web editor also caches the other structural queries (`geometryShapes`, `animations`, `stateMachines`, `events`, `artboards`) under the same dirty bit.

Structural rebuilds share unchanged image buffers and can reuse an existing replayer image definition when the referenced wire ID, MIME type and bytes match. The editor emits `FREE_PATH` for IDs above the new capacity relative to the last submitted draw. Query-only rebuilds never change that comparison. Opening a new document clears the viewport replayer and requests full definitions from the new runtime.

Trim and dash reuse path measurement scratch. Contours retain their piece buffers, including contours unused by a smaller subsequent path. A measured path uses at most 256,000 chord entries, including the starting entry for each cubic. When fewer than two entries remain, remaining cubic lengths are estimated with a straight chord. Web offscreen pools trim idle tail capacity after 60 consecutive low-water frames.

## Verification

The explicit release benchmark performs 400 edits and draw-list builds on a 300-node scene per sample. On the development Mac, the best average of three samples was 24.2 µs per frame compared with 599.8 µs with preview rebuild and full definitions forced after each edit. This measures Rust edit and draw-list time. Browser rasterization and device frame rate are outside this benchmark.

```sh
cd core
cargo test -p vbie-editor-core --release --test scrub_bench -- --ignored --nocapture
```
