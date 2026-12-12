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
| 400-499 | interaction (skippable, since 1.1) |
| 500-599 | text (reserved) |
| 600-699 | rig (reserved) |
| 700-799 | layout (reserved) |
| 800-899 | data (reserved) |
| 900-999 | effects (reserved) |

**Keys (`typeKey`, `propertyKey`, enum values) are never renumbered or reused.** Changes add entries; P1b adds entries only.

Types, properties and enum values carry an optional `"since": "major.minor"` (default `"1.0"`): the format version that introduced the entry. Codegen checks it lies between `<major>.0` and the registry's format version and emits it in all three languages (Rust `since` fields, TS/Dart `<Table>Since` tables). Codegen also rejects unknown registry fields and names that are reserved words in the generated Dart or Rust (for example `in`, `Self`).

### Binary

Little-endian, no padding. Header: magic `VBIE`, major u16, minor u16, minRuntime major u16, minRuntime minor u16, flags u32, then `objectCount varuint` and the objects. An object is `typeKey varuint | propertyCount varuint | (propertyKey varuint | byteLength varuint | value)*`; nothing may follow the last object.

varuint is unsigned LEB128 of a u32: at most 5 bytes, canonical only. Values: uint/id/enum = varuint filling the whole `byteLength`; float = finite f32; color = u32 ARGB; bool = u8 0/1; string = UTF-8; bytes = raw. Counts and lengths are checked against the remaining input before any allocation. Limits: 16 MiB input, 100 000 objects. The writer emits as `version` the newest `since` of every type, property and enum value the document uses, skippable ones included (at least 1.0 and never below `minRuntime`), so a file says its version by content and P1/P2 files stay 1.0; then the written `minRuntime` (see below), flags 0, objects and properties in stored order, and minimal varuints. The reader accepts any minor of major 1.

### JSON

Canonical form written by `write_json`: two-space root indent, one object per line, `\n` line ends, trailing `\n`, `"objects": []` when empty. `null` means the property is absent. Floats are written with Rust's shortest round-trip text and parsed from the raw number text as f32 (never through f64). Colors are `"#AARRGGBB"` (reader also accepts `#RRGGBB`). Bytes are base64 (RFC 4648, with padding). Enums and the keyed `property` use names. The P0 spellings are kept, so migrating a P0 (`0.1`) file only changes the versions: the reader maps `version` 0.1 to 1.0, sets `minRuntime` to 1.0 and records `source_version` = 0.1 in `LoadReport` (the P0 object schema is a subset of v1).

The root `editor` key is editor-only data: runtimes ignore it (not counted in `unknown_properties`), and the editor strips it on export.

Reader leniency: root fields may come in any order; unknown root fields are ignored and unknown or not-owned object fields are ignored, both counted in `unknown_properties`; `minRuntime` is optional (default 1.0); colors accept `#RRGGBB` (alpha `ff`) as well as `#AARRGGBB`. A known property name repeated in one object is an error even when the object's type does not own it.

The JSON reader reads `format`, `version` and `minRuntime` first (objects skipped unparsed) and applies the version gate before parsing any object, as the binary reader does with its header.

Both readers keep only an object's id and the properties its type owns while reading; unknown and not-owned properties are counted and skipped in place, so memory stays bounded by the registry, not by the property count of hostile input.

### Forward compatibility and validation

- Unknown type keys/names skip the object; unknown or not-owned properties are skipped; both are counted in `LoadReport`.
- An object whose `parentId` or required reference points at a skipped or dropped object is dropped, transitively (`dropped_objects`). An optional reference (e.g. `interp`) to such an object is cleared. A reference to an id that never appeared is an error.
- A skipped object seeds orphan dropping only when its id decodes (binary: a canonical varuint filling its value; JSON: an unsigned integer). A skipped object with a missing or undecodable id cannot seed it, so references to it fail as missing.
- JSON `KeyedProperty.property` naming an unknown property drops that `KeyedProperty` (counted in `dropped_objects`) and, through its id, its keyframes. A numeric unknown property key (binary, or a JSON number) is kept, and the runtime ignores the slot; both encodings draw the same.
- Validation order: duplicate ids, orphans, missing parents/references, cycles, required properties, parent/reference types.
- Flags must be 0. `minRuntime` above the reader's format version (1.1) is rejected. Any minor of major 1 is accepted. Unknown enum values are errors.
- Writers (binary and JSON) write `minRuntime` = max(document `min_runtime`, the newest `since` of every type, property and enum value the document uses, skippable ones excluded) and `version` by content (see Binary).

### Evolving v1 (minor bumps)

These changes need a minor format bump (`format.minor` in the registry) and a `since` equal to the new version on the affected entry:

- a new type;
- a new property;
- a new enum value;
- widening a property's `targets` or a type's `parents` among existing types (bump `since` on that property; for `parents`, on the `parentId`-holding type).

Old readers skip unknown types and properties and count them. They cannot skip an unknown enum value or a reference to a type they do not expect: those are errors. A file that uses them is protected by `minRuntime`: the writer raises it to the entry's `since`, and old readers refuse it with `UnsupportedVersion` instead of failing on a value.

`since` is coarse: it versions a whole type, property or enum value, never a single owner, parent or target, so widening any of them bumps the entry's `since`.

A group may be **skippable** (`"skippable": true` and its introducing version `"since"` in `groups`; codegen emits `skippable` on Rust `TypeDef` / `PropDef`, true for the group's entries whose `since` equals the group's, and rejects an entry older than its group). Those entries still raise the written `version`, but never `minRuntime`: a reader older than the group skips their objects (and drops their children) and still draws the rest correctly. A reader that knows the group cannot skip what was added to it later, so entries added to a skippable group after its introducing version, plus new enum values or widened targets/parents of its entries, raise `minRuntime` as usual. Interaction (400-499, since 1.1) is skippable, so a state-machine file is `version 1.1, minRuntime 1.0` and a 1.0 runtime plays its first animation. A group whose content changes what old readers draw (masks) must not be skippable.

Adding a new skippable type as an owner of an existing property needs no `since` bump on that property: an old reader never sees that owner.

### Debug text

Draw-list debug text rounds `n = round_half_away_from_zero(f64(v) * 1000)`, prints `0.000` for `n == 0` (never `-0.000`), otherwise sign, integer part and a 3-digit fraction in integer arithmetic. Domain: |v| < 1e9 by contract; the vector `4e6e6b28` (exactly 1e9) is tested as the boundary. Vectors live in `fixtures/debug-num-vectors.txt`, tested in Rust, TS and Dart.

### Tooling

`vbie` CLI (`vbie-cli`): `validate`, `convert` (by output extension), `dump`. The fixtures `fixtures/bounce.vbie.json` and `fixtures/bounce.vbie` are produced by `convert`.

## Consequences

- Adding a feature is a registry edit plus codegen. Old runtimes skip unknown types and properties; files using new enum values or widened references are refused through `minRuntime` (see "Evolving v1").
- Renumbering is forbidden, so retired entries stay in the registry.
- The binary format is compact but not self-describing; use `vbie convert` to read it.
