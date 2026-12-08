# ADR-0003: Format v1

Status: Accepted

## Context

P0 shipped a `.vbie.json` spike format with string type names and no binary form. P1a freezes format v1: a registry-driven schema, a compact binary encoding and a canonical JSON encoding, with forward-compatible loading.

## Decision

### Registry

`spec/registry.json` is the single source of truth. `core/tools/codegen` (`cargo run -p vbie-codegen`, run in `core/`) generates `vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts` and `runtimes/flutter/lib/src/generated/schema.dart`. Generated files are never edited by hand; CI fails if they drift.

Key ranges (type keys and property keys are separate namespaces):

| Range | Group / reserved for |
|---|---|
| 1-99 | core |
| 100-199 | shapes |
| 200-299 | paint |
| 300-399 | animation |
| 400-499 | interaction (reserved) |
| 500-599 | text (reserved) |
| 600-699 | rig (reserved) |
| 700-799 | layout (reserved) |
| 800-899 | data (reserved) |
| 900-999 | effects (reserved) |

**Keys (`typeKey`, `propertyKey`, enum values) are never renumbered or reused.** Changes add entries; P1b adds entries only.

### Binary

Little-endian, no padding. Header: magic `VBIE`, major u16, minor u16, minRuntime major u16, minRuntime minor u16, flags u32, then `objectCount varuint` and the objects. An object is `typeKey varuint | propertyCount varuint | (propertyKey varuint | byteLength varuint | value)*`; nothing may follow the last object.

varuint is unsigned LEB128 of a u32: at most 5 bytes, canonical only. Values: uint/id/enum = varuint filling the whole `byteLength`; float = finite f32; color = u32 ARGB; bool = u8 0/1; string = UTF-8; bytes = raw. Counts and lengths are checked against the remaining input before any allocation. Limits: 16 MiB input, 100 000 objects. The writer emits version 1.0, the document's `minRuntime`, flags 0, objects and properties in stored order, and minimal varuints. The reader accepts any minor of major 1.

### JSON

Canonical form written by `write_json`: two-space root indent, one object per line, `\n` line ends, trailing `\n`, `"objects": []` when empty. `null` means the property is absent. Floats are written with Rust's shortest round-trip text and parsed from the raw number text as f32 (never through f64). Colors are `"#AARRGGBB"` (reader also accepts `#RRGGBB`). Bytes are base64 (RFC 4648, with padding). Enums and the keyed `property` use names. The P0 spellings are kept, so migrating a P0 (`0.1`) file only changes the versions: the reader maps `version` 0.1 to 1.0, sets `minRuntime` to 1.0 and records `source_version` = 0.1 in `LoadReport` (the P0 object schema is a subset of v1).

Reader leniency: root fields may come in any order; unknown root fields are ignored and unknown or not-owned object fields are ignored, both counted in `unknown_properties`; `minRuntime` is optional (default 1.0); colors accept `#RRGGBB` (alpha `ff`) as well as `#AARRGGBB`.

### Forward compatibility and validation

- Unknown type keys/names skip the object; unknown or not-owned properties are skipped; both are counted in `LoadReport`.
- An object whose `parentId` or required reference points at a skipped or dropped object is dropped, transitively (`dropped_objects`). An optional reference (e.g. `interp`) to such an object is cleared. A reference to an id that never appeared is an error.
- Validation order: duplicate ids, orphans, missing parents/references, cycles, required properties, parent/reference types.
- Flags must be 0. `minRuntime` above 1.0 is rejected. Any minor of major 1 is accepted. Unknown enum values are errors.

### Debug text

Draw-list debug text rounds `n = round_half_away_from_zero(f64(v) * 1000)`, prints `0.000` for `n == 0` (never `-0.000`), otherwise sign, integer part and a 3-digit fraction in integer arithmetic. Domain: |v| < 1e9 by contract; the vector `4e6e6b28` (exactly 1e9) is tested as the boundary. Vectors live in `fixtures/debug-num-vectors.txt`, tested in Rust, TS and Dart.

### Tooling

`vbie` CLI (`vbie-cli`): `validate`, `convert` (by output extension), `dump`. The fixtures `fixtures/bounce.vbie.json` and `fixtures/bounce.vbie` are produced by `convert`.

## Consequences

- Adding a feature is a registry edit plus codegen; old runtimes skip what they do not know.
- Renumbering is forbidden, so retired entries stay in the registry.
- The binary format is compact but not self-describing; use `vbie convert` to read it.
