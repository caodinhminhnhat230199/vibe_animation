# vbie P1a — Format v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Freeze format v1: a registry-driven binary `.vbie` and JSON `.vbie.json` that the core loads interchangeably (P0 files migrated), a `vbie` CLI that converts between them losslessly, and a debug-text rounding rule that Rust, TS and Dart share — with the bounce draw-list goldens unchanged byte for byte.

**Architecture:** `spec/registry.json` is the single source of truth. `vbie-codegen` turns it into `vbie-schema` (Rust tables + consts), a TS module and a Dart module. `vbie-format` keeps one generic document model (objects = type key + ordered property list) and reads/writes both encodings through the registry, then validates structure from the registry (parents, references, required properties). `vbie-runtime` builds its scene from that model via `File::from_bytes`; FFI, WASM and the new `vbie-cli` call it.

**Tech Stack:** Rust (edition 2024, `serde`, `serde_json` with `raw_value`, `thiserror`), TypeScript + Vitest, Dart/Flutter test, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-08-vbie-p1-design.md` (section "P1a — Format v1"; constraints section). Parent spec: `docs/superpowers/specs/2026-11-30-vbie-architecture-design.html` §3 (binary layout).

## Global Constraints

- Rust stable pinned in `rust-toolchain.toml` (repo root); Node 24, pnpm 11.5.1; Flutter 3.47.2 via FVM.
- Workspace lints: `unsafe` only in `vbie-ffi` (plus the one ADR-approved exception in P1c, not in P1a).
- No `unwrap`/`expect` outside tests.
- Core line coverage ≥ 90 % (`vbie-schema`, `vbie-draw`, `vbie-format`, `vbie-runtime`).
- Layer rules: draw/format independent, runtime above, adapters thin (`vbie-ffi`, `vbie-wasm`, `vbie-cli`).
- ≤ ~400 changed lines per task excluding generated files and goldens.
- Conventional commits, local only — no remote, no push.
- Keys (`typeKey`, `propertyKey`, enum values) are never renumbered once in the registry.
- Limits: 16 MiB input, 100 000 objects; JSON object count enforced while streaming; binary counts checked before allocation.
- Every float must be finite as f32.
- Golden files are never edited by hand; existing bounce goldens must stay byte-identical.

Local shell (this Mac): run cargo from `core/` after `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH;`.

## Format v1 contract (shared by every task)

### Registry (`spec/registry.json`)

```json
{
  "format": { "major": 1, "minor": 0 },
  "groups": [
    { "name": "core", "range": [1, 99] },
    { "name": "shapes", "range": [100, 199] },
    { "name": "paint", "range": [200, 299] },
    { "name": "animation", "range": [300, 399] }
  ],
  "reserved": [
    { "range": [400, 499], "for": "interaction" },
    { "range": [500, 599], "for": "text" },
    { "range": [600, 699], "for": "rig" },
    { "range": [700, 799], "for": "layout" },
    { "range": [800, 899], "for": "data" },
    { "range": [900, 999], "for": "effects" }
  ],
  "enums": [
    { "name": "LoopMode", "values": [ { "name": "oneShot", "value": 0 }, { "name": "loop", "value": 1 }, { "name": "pingPong", "value": 2 } ] },
    { "name": "FillRule", "values": [ { "name": "nonzero", "value": 0 }, { "name": "evenodd", "value": 1 } ] }
  ],
  "types": [ { "key": 1, "name": "Artboard", "parents": [] } ],
  "properties": [ { "key": 4, "name": "x", "kind": "float", "owners": ["Shape"], "default": 0 } ]
}
```

Field rules (enforced by the codegen, each violation exits 1 with a message):
- Type: `key` (u16), `name` (PascalCase, unique), `parents` = allowed type names of the `parentId` target (empty = top-level). No inheritance.
- Property: `key` (u16), `name` (camelCase, unique registry-wide), `kind` ∈ `uint | float | color | string | bytes | bool | id | enum`, `owners` = array of type names, or `"all"` (only key 1) or `"children"` (only key 2: every type with non-empty `parents`).
  - `required: true` XOR `default` for every kind except `id`; `id` may be `required: true` or neither (optional reference), never `default`.
  - `default` JSON form: number (float/uint), `"#AARRGGBB"` (color), string, bool, enum value name.
  - `enum` (kind `enum` only): name of an entry in `enums`.
  - `targets` (kind `id` only, optional): allowed type names of the referenced object; absent = any type.
  - `jsonAs: "propertyName"` (kind `uint` only): JSON reads/writes the registry name of a property key instead of the number.
- Keys: type keys and property keys are separate namespaces; every key must lie in one `groups` range and in no `reserved` range; groups and reserved ranges never overlap.

P1a content (complete; P1b adds entries only):

| typeKey | type | parents |
|---|---|---|
| 1 | Artboard | — |
| 100 | Shape | Artboard |
| 101 | Rect | Shape |
| 200 | Fill | Shape |
| 201 | SolidColor | Fill |
| 300 | Animation | — |
| 301 | KeyedProperty | Animation |
| 302 | Keyframe | KeyedProperty |
| 303 | CubicInterpolator | — |

| key | property | kind | owners | required / default |
|---|---|---|---|---|
| 1 | id | id | `"all"` | required |
| 2 | parentId | id | `"children"` | required |
| 3 | name | string | Artboard, Shape, Animation | `""` |
| 4 | x | float | Shape | 0 |
| 5 | y | float | Shape | 0 |
| 6 | rotation | float (radians) | Shape | 0 |
| 7 | scaleX | float | Shape | 1 |
| 8 | scaleY | float | Shape | 1 |
| 9 | width | float | Artboard, Rect | required |
| 10 | height | float | Artboard, Rect | required |
| 200 | fillRule | enum FillRule | Fill | `"nonzero"` |
| 201 | color | color | SolidColor | required |
| 300 | duration | float | Animation | required |
| 301 | loop | enum LoopMode | Animation | `"oneShot"` |
| 302 | objectId | id, targets [Shape] | KeyedProperty | required |
| 303 | property | uint, `jsonAs: "propertyName"` | KeyedProperty | required |
| 304 | time | float | Keyframe | required |
| 305 | value | float | Keyframe | required |
| 306 | interp | id, targets [CubicInterpolator] | Keyframe | optional (absent = linear) |
| 307–310 | x1, y1, x2, y2 | float | CubicInterpolator | required |

### Binary `.vbie` (all integers little-endian, no padding)

| offset | size | field |
|---|---|---|
| 0 | 4 | magic `56 42 49 45` (`"VBIE"`) |
| 4 | 2 | major u16 (= 1) |
| 6 | 2 | minor u16 (= 0) |
| 8 | 2 | minRuntime major u16 |
| 10 | 2 | minRuntime minor u16 |
| 12 | 4 | flags u32 (= 0) |
| 16 | — | `objectCount varuint`, then objects |

- Object = `typeKey varuint | propertyCount varuint | (propertyKey varuint | byteLength varuint | value[byteLength])*`. Nothing may follow the last object.
- **varuint = unsigned LEB128 of a u32**: 7 bits per byte, low group first, high bit = continuation; at most 5 bytes; value ≤ `u32::MAX`; canonical only (a multi-byte encoding whose last byte is `0x00` is rejected). Vectors: `0 → 00`, `127 → 7f`, `128 → 80 01`, `300 → ac 02`, `16384 → 80 80 01`, `4294967295 → ff ff ff ff 0f`.
- Values: uint/id/enum = varuint filling exactly `byteLength`; float = f32 (len 4, finite); color = u32 ARGB (len 4); bool = u8 0/1 (len 1); string = UTF-8; bytes = raw.
- Reader rules: major ≠ 1 → `UnsupportedVersion(major.minor)`; minRuntime > 1.0 → `UnsupportedVersion(minRuntime)`; flags ≠ 0 → `UnsupportedFlags(flags)`; any minor accepted. Unknown typeKey (incl. > 65535) → object skipped, counted. Property key unknown or not owned by the object's type → skipped by length, counted (not counted inside skipped objects).
- Writer: version 1.0, `doc.min_runtime`, flags 0, objects and properties in stored order, minimal varuints.

### JSON `.vbie.json` v1

Canonical text written by `write_json` (pinned; two-space root indent, one object per line, `\n` line ends, trailing `\n`, `"objects": []` when empty):

```
{
  "format": "vbie",
  "version": { "major": 1, "minor": 0 },
  "minRuntime": { "major": 1, "minor": 0 },
  "objects": [
    { "type": "Artboard", "id": 1, "name": "Main", "width": 200, "height": 200 },
    { "type": "SolidColor", "id": 5, "parentId": 4, "color": "#FF3B5BDB" }
  ]
}
```

- Value text: uint/id = decimal; float = Rust `format!("{}", v_f32)` (shortest round-trip, e.g. `200`, `0.42`, `3.1415927`, `-0`); color = `"#AARRGGBB"` uppercase; string = `serde_json` escaping; bool = `true`/`false`; enum = value name; `property` = property name (number if the key is unknown); bytes = base64 RFC 4648 with padding.
- Reader: root fields in any order; unknown root fields and unknown/not-owned object fields ignored and counted in `unknown_properties`; unknown `type` names skipped and counted; `null` = property absent; floats parsed from the raw number text with `str::parse::<f32>` (never via f64); colors accept `#RRGGBB` (alpha `ff`) and `#AARRGGBB`; `minRuntime` optional (default 1.0).
- Versions: `0.1` = P0 → migrated (the P0 object schema is a subset of v1, so migration only sets `min_runtime = 1.0` and records `source_version = 0.1`); `1.x` accepted when minRuntime ≤ 1.0; anything else → `UnsupportedVersion`.

### Structural validation and forward compatibility (both encodings)

Order: duplicate ids → drop orphans → missing parents/references → cycles → required properties → parent/reference types.
- Orphans: an object whose `parentId` or a **required** `id` reference points at a skipped (unknown-type) or dropped object is dropped, transitively, counted in `dropped_objects`. An **optional** reference (e.g. `interp`) to a skipped/dropped object is removed. A reference to an id that never appeared is `MissingParent`.

### Debug-text numbers (Rust, TS, Dart)

`n = round_half_away_from_zero(f64(v) × 1000)` as an integer; `n == 0` prints `0.000` (so `-0` never appears); else `sign + |n| / 1000 + "." + 3-digit zero-padded |n| % 1000`, all in integer arithmetic. f32→f64×1000 is exact (24 + 7 significant bits). Contract domain |v| < 1e9; goldens stay far inside it. Shared vectors: `fixtures/debug-num-vectors.txt` (Task 6). Verified: the four bounce goldens contain no value whose text changes.

## Review Focus

1. A truncated or bit-flipped `.vbie` (download cut short, disk corruption) → `Err`, never a panic or hang — Task 2 `every_truncation_is_an_error`, `bitflips_never_panic`.
2. A binary whose counts/lengths claim gigabytes (`propertyCount`/`byteLength` = `u32::MAX`, `objectCount` 100 001) → error before any large allocation — Task 2 `huge_counts_fail_before_allocation`.
3. Hand-written JSON with fields in any order (`type` last, `version` after `objects`) → loads the same — Task 3 `field_order_does_not_matter`.
4. Float values surviving JSON → binary → JSON exactly (designers diff files) — Task 3 `float_text_round_trips` (10 000 pseudo-random finite f32 bit patterns).
5. Names with quotes, escapes and non-ASCII (`"Bọ \"x\" é"`) through both encodings; invalid UTF-8 in binary is an error — Task 3 `string_escapes_round_trip`, Task 2 `rejects_bad_values`.

---

## File Structure

```
spec/registry.json                                   # T1 source of truth
core/Cargo.toml                                      # T1/T7 add members
core/tools/codegen/{Cargo.toml, src/main.rs, src/registry.rs, src/emit.rs}   # T1
core/crates/vbie-schema/{Cargo.toml, src/lib.rs}     # T1 hand-written types + lookups
core/crates/vbie-schema/src/generated.rs             # T1 generated
runtimes/web/src/generated/schema.ts                 # T1 generated
runtimes/flutter/lib/src/generated/schema.dart       # T1 generated
core/crates/vbie-format/src/model.rs                 # T2 Version, limits, Value, Property, Object, Document, LoadReport
core/crates/vbie-format/src/varuint.rs               # T2
core/crates/vbie-format/src/binary.rs                # T2 read_binary / write_binary
core/crates/vbie-format/src/p0/{mod.rs, document.rs, object.rs, validate.rs}  # T2 moved, T5 deleted
core/crates/vbie-format/src/json.rs                  # T3 read_json / write_json
core/crates/vbie-format/src/base64.rs                # T3
core/crates/vbie-format/src/check.rs                 # T4 registry-driven validation + orphan dropping
core/crates/vbie-format/src/{lib.rs, error.rs, color.rs}
core/crates/vbie-format/tests/{binary.rs, json.rs, check.rs}
core/crates/vbie-runtime/src/{file.rs, animation/keyed.rs, animation/player.rs, model/artboard.rs, instance.rs}  # T5
core/crates/vbie-ffi/{src/lib.rs, include/vbie.h, tests/abi.rs}                 # T5
core/crates/vbie-wasm/src/lib.rs                                                # T5
core/crates/vbie-draw/src/debug.rs, runtimes/web/src/render/decode.ts, runtimes/flutter/lib/src/render/debug_dump.dart  # T6
fixtures/debug-num-vectors.txt                                                  # T6
core/crates/vbie-cli/{Cargo.toml, src/main.rs, tests/cli.rs}                    # T7
fixtures/legacy/bounce-0.1.vbie.json (T3), fixtures/bounce.vbie.json (T7, v1), fixtures/bounce.vbie (T7)
docs/adr/0003-format-v1.md                                                      # T7
.github/workflows/ci.yml, AGENTS.md, core/AGENTS.md, runtimes/*/AGENTS.md
```

---

### Task 1: Registry, `vbie-codegen`, generated schema in three languages

**Files:**
- Create: `spec/registry.json` (contract above), `core/tools/codegen/{Cargo.toml, src/main.rs, src/registry.rs, src/emit.rs}`, `core/crates/vbie-schema/{Cargo.toml, src/lib.rs}`
- Generate: `core/crates/vbie-schema/src/generated.rs`, `runtimes/web/src/generated/schema.ts`, `runtimes/flutter/lib/src/generated/schema.dart`
- Test: unit tests in `core/tools/codegen/src/*.rs` and `core/crates/vbie-schema/src/lib.rs`; `runtimes/web/test/schema.test.ts`; `runtimes/flutter/test/schema_test.dart`
- Modify: `core/Cargo.toml` (members `crates/vbie-schema`, `tools/codegen`), `.github/workflows/ci.yml`, `AGENTS.md`, `core/AGENTS.md`, `runtimes/web/AGENTS.md`, `runtimes/flutter/AGENTS.md`

**Interfaces:**
- Produces (`vbie_schema`, hand-written in `lib.rs`; `mod generated; pub use generated::*;`):
  - `pub enum Kind { Uint, Float, Color, String, Bytes, Bool, Id, Enum }` (`Debug, Clone, Copy, PartialEq, Eq`)
  - `pub enum DefaultValue { None, Uint(u32), Float(f32), Color(u32), String(&'static str), Bool(bool), Enum(u32) }` (`Debug, Clone, Copy, PartialEq`)
  - `pub struct TypeDef { pub key: u16, pub name: &'static str, pub parents: &'static [u16], pub parents_text: &'static str }` — `parents_text` = parent names joined with `" or "`.
  - `pub struct PropDef { pub key: u16, pub name: &'static str, pub kind: Kind, pub owners: &'static [u16], pub required: bool, pub default: DefaultValue, pub enum_values: &'static [(&'static str, u32)], pub targets: &'static [u16], pub targets_text: &'static str, pub json_property_name: bool }`; `impl PropDef { pub fn owned_by(&self, type_key: u16) -> bool }`
  - `pub fn type_def(key: u16) -> Option<&'static TypeDef>`, `type_by_name(&str)`, `prop_def(key: u16) -> Option<&'static PropDef>`, `prop_by_name(&str)` — linear scans (`// ponytail: linear scan over ~30 entries; index if the registry grows past a few hundred`).
- Produces (generated `generated.rs`, header `// @generated by vbie-codegen from spec/registry.json. Do not edit.`): `pub const FORMAT_MAJOR: u16 = 1; pub const FORMAT_MINOR: u16 = 0;`, `pub mod types { pub const ARTBOARD: u16 = 1; … CUBIC_INTERPOLATOR: u16 = 303; }`, `pub mod props { pub const ID: u16 = 1; PARENT_ID = 2; … SCALE_X = 7; … FILL_RULE = 200; … X1 = 307; … }` (SCREAMING_SNAKE of the name), `pub enum LoopMode { OneShot = 0, Loop = 1, PingPong = 2 }`, `pub enum FillRule { Nonzero = 0, Evenodd = 1 }` (variant = name with first letter upper-cased; `Debug, Clone, Copy, PartialEq, Eq`; `pub const fn from_u32(v: u32) -> Option<Self>`), `pub static TYPES: &[TypeDef]`, `pub static PROPS: &[PropDef]` (both sorted by key, `"all"`/`"children"` expanded), `pub static RESERVED: &[(u16, u16, &str)]`.
- Produces (TS `schema.ts`): `export const FORMAT_VERSION = { major: 1, minor: 0 } as const;` and `export const TypeKey = { Artboard: 1, … } as const;`, `PropertyKey = { id: 1, … scaleX: 7, … }`, `LoopMode = { oneShot: 0, loop: 1, pingPong: 2 }`, `FillRule = { nonzero: 0, evenodd: 1 }` (all `as const`, registry names as keys, one entry per line).
- Produces (Dart `schema.dart`): `abstract final class FormatVersion { static const major = 1; static const minor = 0; }`, `TypeKey` (lowerCamel type names: `artboard`, `keyedProperty`, `cubicInterpolator`), `PropertyKey`, `LoopMode`, `FillRule` — one `static const name = value;` per line, `dart format`-stable.
- Codegen: `registry::load(json: &str) -> Result<Registry, String>` (parse + every field rule), `emit::rust(&Registry) -> String`, `emit::ts(&Registry) -> String`, `emit::dart(&Registry) -> String`. `main` resolves the repo root from `env!("CARGO_MANIFEST_DIR")/../../..`, writes the three files, then runs `rustfmt --edition 2024 <generated.rs>`; any error → message on stderr, `ExitCode::FAILURE`.

- [ ] **Step 1: Write `spec/registry.json`** with exactly the P1a tables and the groups/reserved/enums above.
- [ ] **Step 2: Write failing codegen tests**
  - `real_registry_is_valid`: `load(include_str!("../../../../spec/registry.json"))` is `Ok`, 9 types, 23 properties.
  - `rejects_duplicate_key`: two properties with key 4 → `Err` containing `duplicate property key 4`.
  - `rejects_reserved_key`: type key 400 → `Err` containing `key 400 is reserved for interaction`.
  - `rejects_key_outside_groups`: property key 1000 → `Err` containing `key 1000 is outside every group`.
  - `rejects_unknown_owner`: owners `["Nope"]` → `Err` containing `unknown type "Nope"`.
  - `rejects_required_with_default`: `x` with both → `Err` containing `property x: required and default are exclusive`.
  - `emits_all_languages`: for the real registry, `rust()` contains `pub const SCALE_X: u16 = 7;` and `pub const CUBIC_INTERPOLATOR: u16 = 303;`; `ts()` contains `  scaleX: 7,`; `dart()` contains `  static const cubicInterpolator = 303;`.
- [ ] **Step 3:** `cargo test -p vbie-codegen` → FAIL (not defined).
- [ ] **Step 4: Implement** `registry.rs` (serde structs + rules), `emit.rs`, `main.rs`; create `vbie-schema` (`Cargo.toml` with no dependencies, `[lints] workspace = true`) and run `cargo run -p vbie-codegen`.
- [ ] **Step 5: Schema tests** in `vbie-schema/src/lib.rs`, test `lookups_by_key_and_name`: `type_by_name("Shape").map(|t| t.key) == Some(100)`; `prop_def(props::SCALE_X).unwrap().default == DefaultValue::Float(1.0)`; `prop_by_name("parentId").unwrap().owned_by(types::SHAPE)`; `!prop_def(props::PARENT_ID).unwrap().owned_by(types::ARTBOARD)`; `prop_def(props::ID).unwrap().owned_by(types::CUBIC_INTERPOLATOR)`; `type_def(types::KEYFRAME).unwrap().parents_text == "KeyedProperty"`; `LoopMode::from_u32(2) == Some(LoopMode::PingPong)`; `LoopMode::from_u32(3) == None`; `type_def(400).is_none()`.
- [ ] **Step 6: TS + Dart tests.** `schema.test.ts` `generated_keys`: `TypeKey.Artboard === 1`, `PropertyKey.scaleX === 7`, `LoopMode.pingPong === 2`. `schema_test.dart` `generated keys`: `TypeKey.cubicInterpolator == 303`, `PropertyKey.fillRule == 200`, `FillRule.evenodd == 1`.
- [ ] **Step 7: Verify**
  - `cargo test -p vbie-codegen -p vbie-schema` → PASS; `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → clean.
  - `cargo run -p vbie-codegen && git status --porcelain -- crates/vbie-schema/src/generated.rs ../runtimes/web/src/generated ../runtimes/flutter/lib/src/generated` after committing → empty (idempotent).
  - `pnpm --filter @vbie/web test`, `pnpm --filter @vbie/web exec tsc --noEmit`, `pnpm --filter @vbie/web lint` → PASS.
  - In `runtimes/flutter`: `fvm flutter test test/schema_test.dart`, `fvm dart analyze --fatal-infos`, `fvm dart format --set-exit-if-changed lib/src/generated` → PASS / no changes.
- [ ] **Step 8: CI + docs.** In the `rust` job add `--package vbie-schema` to the llvm-cov command and, after `cargo test`:
  ```yaml
  - name: Generated schema is up to date
    run: |
      cargo run -p vbie-codegen
      test -z "$(git status --porcelain -- crates/vbie-schema/src/generated.rs ../runtimes/web/src/generated ../runtimes/flutter/lib/src/generated)"
  ```
  `AGENTS.md`: repo map gains `spec/registry.json` ("edit, then `cargo run -p vbie-codegen` in core/; never edit generated files") and `core/tools/codegen`; layer rule becomes `vbie-format` → `vbie-schema`; `vbie-runtime` → `vbie-draw`, `vbie-format`, `vbie-schema`; `vbie-ffi`/`vbie-wasm`/`vbie-cli` → `vbie-runtime`. `core/AGENTS.md`: level 0 `vbie-schema` (generated, no deps). Web/Flutter `AGENTS.md`: one line each on `src/generated/` / `lib/src/generated/`.
- [ ] **Step 9: Commit** `feat(spec): add format v1 registry and schema codegen`

---

### Task 2: `vbie-format` — v1 model, varuint, binary reader/writer

**Files:**
- Create: `core/crates/vbie-format/src/{model.rs, varuint.rs, binary.rs}`, `core/crates/vbie-format/tests/binary.rs`
- Move (git mv, imports only): `src/{document.rs, object.rs, validate.rs}` → `src/p0/{document.rs, object.rs, validate.rs}` + `src/p0/mod.rs`; `Version`, `MAX_BYTES`, `MAX_OBJECTS` move to `model.rs`.
- Modify: `src/lib.rs`, `src/error.rs`, `Cargo.toml` (dep `vbie-schema`); runtime/ffi/tests imports `vbie_format::{Object, LoopMode, PropertyKey, FillRuleObj, parse_json, SUPPORTED}` → `vbie_format::p0::…` (`core/crates/vbie-runtime/src/{file.rs, animation/keyed.rs, animation/player.rs, model/artboard.rs}`, `vbie-format/tests/parse_fixture.rs`).

**Interfaces:**
- Consumes: `vbie_schema::{prop_def, type_def, Kind, PropDef, FORMAT_MAJOR, FORMAT_MINOR, props}`.
- Produces (root of `vbie_format`):
  - `pub struct Version { pub major: u16, pub minor: u16 }` (+ `Default`, `PartialOrd`/`Ord` by (major, minor), serde `Deserialize`); `pub const MAX_BYTES: usize = 16 * 1024 * 1024; pub const MAX_OBJECTS: usize = 100_000;`
  - `pub enum Value { Uint(u32), Float(f32), Color(u32), String(String), Bytes(Vec<u8>), Bool(bool), Id(u32), Enum(u32) }`; `pub struct Property { pub key: u16, pub value: Value }`; `pub struct Object { pub type_key: u16, pub properties: Vec<Property> }`; `pub struct Document { pub min_runtime: Version, pub objects: Vec<Object> }` (all `Debug, Clone, PartialEq`).
  - `impl Object`: `get(&self, key: u16) -> Option<&Value>`; `id(&self) -> u32` (0 if absent); `parent_id(&self) -> Option<u32>`; `float(&self, key) -> f32`, `uint(&self, key) -> u32` (Uint/Id/Enum), `color(&self, key) -> u32`, `string(&self, key) -> &str` — stored value, else registry default, else zero/empty; `reference(&self, key) -> Option<u32>`.
  - `pub struct LoadReport { pub source_version: Version, pub unknown_types: u32, pub unknown_properties: u32, pub dropped_objects: u32 }` (`Debug, Clone, Copy, PartialEq, Eq, Default`).
  - `pub fn read_binary(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError>`; `pub fn write_binary(doc: &Document) -> Vec<u8>`.
  - `pub(crate) fn read_varuint(bytes: &[u8], pos: &mut usize) -> Result<u32, FormatError>`; `pub(crate) fn write_varuint(out: &mut Vec<u8>, v: u32)`.
  - Internal for Task 4: `read_binary` also collects `skipped_ids: Vec<u32>` (key-1 varuint of each skipped object, when decodable).
  - `FormatError` gains: `UnsupportedFlags(u32)`, `Truncated { offset: usize }`, `BadVarint { offset: usize }` (offset = first byte of the varuint), `TrailingBytes { offset: usize }`, `BadValue { id: u32, field: &'static str }`, `MissingProperty { id: u32, field: &'static str }`, `DuplicateProperty { id: u32, field: &'static str }`. `UnsupportedType` stays until Task 5.

- [ ] **Step 1: Write failing tests**
  - `varuint.rs` unit `varuint_vectors` (the six contract vectors, both directions) and `varuint_rejects`: `[0x80]`, `[0x80, 0x00]` (overlong), `[0xff,0xff,0xff,0xff,0x10]` (> u32), `[0xff;6]` → each `BadVarint { offset: 0 }`.
  - `tests/binary.rs`, helper `obj(type_key, &[(key, Value)]) -> Object`. Every document a test expects to load must be structurally valid (parents, references, required properties), because Task 4 adds validation to this reader:
    - `writes_exact_bytes_for_minimal_artboard`: Artboard `{id 1, width 200, height 100}`, `min_runtime 1.0` → `56 42 49 45 01 00 00 00 01 00 00 00 00 00 00 00 | 01 | 01 03 | 01 01 01 | 09 04 00 00 48 43 | 0a 04 00 00 c8 42`.
    - `reads_what_it_writes`: a doc with all nine P1a types (Animation typeKey 300 exercises the 2-byte varuint `ac 02`) and kinds uint/float/color/string/id/enum → `read_binary(&write_binary(&d))` gives `d` and a zero report with `source_version == Version { major: 1, minor: 0 }`.
    - `skips_unknown_type_and_property`: object typeKey 999 + Artboard with extra key 450 → `Ok`, 1 object, report `unknown_types 1, unknown_properties 1`.
    - `property_not_owned_by_type_is_unknown`: Artboard carrying key 4 (`x`) → dropped, `unknown_properties 1`.
    - `rejects_bad_header`: 15 bytes → `Truncated { offset: 0 }`; magic `VBIF` → `WrongFormat`; major 2 → `UnsupportedVersion(Version { major: 2, minor: 0 })`; minRuntime 1.1 → `UnsupportedVersion(Version { major: 1, minor: 1 })`; flags 1 → `UnsupportedFlags(1)`.
    - `accepts_minor_above_supported`: version 1.7, minRuntime 1.0 → `Ok`, `source_version` 1.7.
    - `rejects_bad_values` (Artboard id 1): width len 3 → `BadValue { id: 1, field: "width" }`; width = NaN bits → `InvalidNumber { id: 1, field: "width" }`; Animation id 1 `loop` = 3 → `BadValue { id: 1, field: "loop" }`; name bytes `ff fe` → `BadValue { id: 1, field: "name" }`; id value `80 00` (len 2) → `BadValue { id: 0, field: "id" }`.
    - `rejects_duplicate_property`: width twice → `DuplicateProperty { id: 1, field: "width" }`.
    - `rejects_trailing_bytes`: valid file + `00` → `TrailingBytes { offset: len_before }`.
    - `rejects_too_many_objects`: header + varuint 100 001 → `TooManyObjects(100_001)`; `rejects_too_large`: 16 MiB + 1 → `TooLarge { .. }`.
    - Review Focus: `every_truncation_is_an_error` (the `reads_what_it_writes` file cut at every length `0..len` → `Err`); `bitflips_never_panic` (each byte xor `0xff`, and xor `0x01`, → no panic); `huge_counts_fail_before_allocation` (`propertyCount = u32::MAX` → `Truncated`; `byteLength = u32::MAX` → `Truncated`).
- [ ] **Step 2:** `cargo test -p vbie-format` → new tests FAIL to compile.
- [ ] **Step 3: Implement.** Move P0 modules into `p0` and fix imports (behavior unchanged). `binary.rs`: header → objects; per object read all `(key, slice)` pairs first, take the id from key 1, then decode known owned keys by `PropDef.kind` with the exact-length rules; check `objectCount ≤ MAX_OBJECTS` and each count ≤ remaining bytes / 2 (`Truncated { offset }`) before `Vec::with_capacity`; enum values must appear in `PropDef.enum_values`.
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt → PASS (P0 path and goldens untouched).
- [ ] **Step 5: Commit** `feat(format): add v1 document model and binary reader/writer`

---

### Task 3: `vbie-format` — JSON v1 reader/writer, P0 migration, `from_bytes`

**Files:**
- Create: `core/crates/vbie-format/src/{json.rs, base64.rs}`, `core/crates/vbie-format/tests/json.rs`, `fixtures/legacy/bounce-0.1.vbie.json` (`cp` of today's `fixtures/bounce.vbie.json`; the original stays until Task 7)
- Modify: `src/lib.rs`, `core/Cargo.toml` (`serde_json = { version = "1", features = ["raw_value"] }`)

**Interfaces:**
- Consumes: Task 2 model, `parse_color`, `vbie_schema::{prop_by_name, type_by_name, prop_def}`.
- Produces: `pub fn read_json(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError>`; `pub fn write_json(doc: &Document) -> String`; `pub fn from_bytes(bytes: &[u8]) -> Result<(Document, LoadReport), FormatError>` (size check, then `bytes.starts_with(b"VBIE")` → binary; first byte after ASCII whitespace is `{` → JSON; else `WrongFormat`); `pub(crate) fn encode(&[u8]) -> String` / `decode(&str) -> Option<Vec<u8>>` in `base64.rs`. `read_json` also collects `skipped_ids` for Task 4.
- Approach (not determined by tests): `serde_json::Deserializer::from_slice` + `DeserializeSeed` visitors. The `objects` `SeqAccess` counts elements and fails at element 100 001 without building a `Vec<Value>`; each object is a `MapAccess` of `(&str key, &RawValue)` kept in text order; domain errors are stashed in a `&mut Option<FormatError>` side slot, the visitor returns `de::Error::custom`, and `read_json` returns the stashed error when set (otherwise `Json(msg)`).

- [ ] **Step 1: Write failing tests** (`tests/json.rs`; `const LEGACY` = `include_str!` of the legacy fixture). As in Task 2, documents expected to load must be structurally valid (e.g. a Keyframe sits under KeyedProperty → Animation with `objectId` → Shape → Artboard), because Task 4 adds validation to this reader.
  - `writes_exact_text_minimal`: Artboard `{id 1, width 200, height 100}` → exactly
    `"{\n  \"format\": \"vbie\",\n  \"version\": { \"major\": 1, \"minor\": 0 },\n  \"minRuntime\": { \"major\": 1, \"minor\": 0 },\n  \"objects\": [\n    { \"type\": \"Artboard\", \"id\": 1, \"width\": 200, \"height\": 100 }\n  ]\n}\n"`; an empty doc writes `"objects": []`.
  - `migrates_p0_bounce`: `read_json(LEGACY)` → `source_version == Version { major: 0, minor: 1 }`, `min_runtime` 1.0, 13 objects, `objects[1].float(props::SCALE_X) == 1.0`, `objects[4].color(props::COLOR) == 0xff3b5bdb`, `objects[7].uint(props::PROPERTY) == u32::from(props::Y)`.
  - `bounce_round_trips_both_ways`: `d` from LEGACY: `read_binary(&write_binary(&d)).0 == d`; `read_json(write_json(&d).as_bytes()).0 == d`; `write_binary(&read_json(write_json(&d).as_bytes())?.0) == write_binary(&d)`.
  - `version_rules`: `{"major":0,"minor":2}` and `{"major":2,"minor":0}` → `UnsupportedVersion`; `1.3` with no minRuntime → `Ok`; minRuntime `1.1` → `UnsupportedVersion(Version { major: 1, minor: 1 })`; `"format": "lottie"` → `WrongFormat`.
  - `skips_unknown_type_field_and_root_field`: root `"editor": {}`, `{"type":"Bone","id":7}`, Artboard with `"zz": 1` → `Ok`, report `unknown_types 1, unknown_properties 2`.
  - `json_null_is_absent`: Keyframe `"interp": null` → `reference(props::INTERP) == None`.
  - `rejects_bad_values`: `"id": 1.0` → `BadValue { id: 0, field: "id" }`; Animation `"loop": "bounce"` → `BadValue { id: 2, field: "loop" }`; `"property": "nope"` → `BadValue { .., field: "property" }`; `"name": 5` → `BadValue { .., field: "name" }`; `"color": "blue"` → `InvalidColor("blue")`; Shape `"x": 1e39` → `InvalidNumber { id: 2, field: "x" }`; `"width": 1e999` → `InvalidNumber { .. }` or `Json(_)`.
  - `rejects_duplicate_property`: Shape `"x": 1, "x": 2` → `DuplicateProperty { id: 2, field: "x" }`.
  - `rejects_too_many_objects`: 100 001 × `{"type":"Zz"}` → `TooManyObjects(100_001)`; `rejects_too_large`; `garbage_never_panics` (port the P0 LCG test to `from_bytes`).
  - `from_bytes_detects_both`: binary of the minimal doc and `b"\n  {…}"` both `Ok`; `b"nope"` → `WrongFormat`.
  - `base64_vectors` (unit): `"" "f" "fo" "foo" "foobar"` ↔ `"" "Zg==" "Zm8=" "Zm9v" "Zm9vYmFy"`; `decode("Zg=")` is `None`.
  - Review Focus: `field_order_does_not_matter` (root `objects` before `version`, object `type` last → same `Document` as canonical); `float_text_round_trips` (10 000 LCG u32s, skip non-finite, Shape `x = f32::from_bits(b)` → `write_json` → `read_json` → identical bits, including `-0.0`); `string_escapes_round_trip` (`name = "Bọ \"x\" \\ é\n"` through JSON and binary → equal).
- [ ] **Step 2:** `cargo test -p vbie-format --test json` → FAIL.
- [ ] **Step 3: Implement** `json.rs`, `base64.rs`, `from_bytes` per the contract (value parsing by kind: float `raw.get().parse::<f32>()` then finite check; uint/id `parse::<u32>()`; strings via `serde_json::from_str::<String>`).
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt → PASS.
- [ ] **Step 5: Commit** `feat(format): add JSON v1 reader/writer, P0 migration and from_bytes`

---

### Task 4: `vbie-format` — registry-driven validation and orphan dropping

**Files:**
- Create: `core/crates/vbie-format/src/check.rs`, `core/crates/vbie-format/tests/check.rs`
- Modify: `src/binary.rs`, `src/json.rs` (call `check` before returning)

**Interfaces:**
- Consumes: `TypeDef.parents/parents_text`, `PropDef.required/targets/targets_text/kind`, `skipped_ids` from both readers.
- Produces: `pub(crate) fn check(doc: &mut Document, report: &mut LoadReport, skipped_ids: &[u32]) -> Result<(), FormatError>`, in the contract's order. After this task every `Document` returned by `read_binary`/`read_json`/`from_bytes` is valid. Errors reuse `DuplicateId`, `MissingParent { id, parent_id }` (also for references), `ParentCycle`, `MissingProperty { id, field }`, `WrongParentType { id, expected }` with `expected = parents_text` or `targets_text`.
- Orphan dropping: one index `target id → holder indices` over `parentId` and required id references, then a BFS from `skipped_ids` (linear time); optional references to skipped/dropped ids are removed afterwards.

- [ ] **Step 1: Write failing tests** (`tests/check.rs`, JSON via `read_json`, `BOARD` and `shape(id, parent)` helpers ported from P0 with version 1.0)
  - Ported: `parses_bounce_fixture` (LEGACY: 1 Artboard, 2 KeyedProperty, 4 Keyframe); `rejects_duplicate_id` → `DuplicateId(1)`; `rejects_missing_parent` → `MissingParent { id: 2, parent_id: 99 }`; `rejects_parent_cycle` → `ParentCycle(_)`; `rejects_wrong_parent_type` (Rect under Artboard) → `WrongParentType { id: 2, expected: "Shape" }`; `rejects_wrong_reference_type` (Keyframe `interp` → Artboard) → `WrongParentType { id: 5, expected: "CubicInterpolator" }`; `long_parent_chain_is_not_quadratic` (50 000 shapes) → `WrongParentType { .. }`.
  - `rejects_missing_required`: Rect without `width` → `MissingProperty { id: 3, field: "width" }`; Shape without `parentId` → `MissingProperty { id: 2, field: "parentId" }`; object without `id` → `MissingProperty { id: 0, field: "id" }`.
  - `drops_children_of_unknown_type`: Artboard 1, `{"type":"Ellipse2","id":2,"parentId":1}`, Fill 3 → 2, SolidColor 4 → 3 → `Ok`, objects `[Artboard]`, report `unknown_types 1, dropped_objects 2`.
  - `drops_holder_of_required_reference`: KeyedProperty `objectId` → unknown-type id → KeyedProperty and its 2 Keyframes dropped (`dropped_objects 3`).
  - `clears_optional_reference_to_dropped`: Keyframe `interp` → unknown-type id → keyframe kept, `reference(props::INTERP) == None`, `dropped_objects 0`.
  - `orphan_chain_is_linear`: unknown root id 1, then Shapes 2..=50 000 each parented to the previous → `Ok`, 0 objects, `dropped_objects 49_999`.
  - `binary_is_checked_too`: `read_binary` of a binary with a Shape whose parent is missing → `MissingParent { id: 2, parent_id: 99 }`.
- [ ] **Step 2:** `cargo test -p vbie-format --test check` → FAIL.
- [ ] **Step 3: Implement** `check.rs` and wire it into both readers.
- [ ] **Step 4:** `cargo test --workspace`, clippy, fmt; `cargo llvm-cov --package vbie-format --fail-under-lines 90` → PASS.
- [ ] **Step 5: Commit** `feat(format): validate v1 documents from the registry`

---

### Task 5: Runtime, FFI and WASM load through `from_bytes`; remove the P0 model

**Files:**
- Modify: `core/crates/vbie-runtime/{Cargo.toml (dep vbie-schema), src/file.rs, src/animation/keyed.rs, src/animation/player.rs, src/model/artboard.rs, src/instance.rs, tests/golden.rs}`, `core/crates/vbie-ffi/{src/lib.rs, include/vbie.h (cbindgen), tests/abi.rs}`, `core/crates/vbie-wasm/src/lib.rs`, `core/crates/vbie-format/src/{lib.rs, error.rs}`, `core/AGENTS.md`
- Delete: `core/crates/vbie-format/src/p0/`, `core/crates/vbie-format/tests/parse_fixture.rs`, `FormatError::UnsupportedType`

**Interfaces:**
- Consumes: `vbie_format::{from_bytes, Document, Object}`, `vbie_schema::{types, props, LoopMode, FillRule}`.
- Produces:
  - `File::from_bytes(bytes: &[u8]) -> Result<File, RuntimeError>` (binary or JSON); `File::from_json` keeps its signature and calls `from_bytes`; `File::artboard_size(&self, index: usize) -> Option<(f32, f32)>`.
  - `KeyedProperty { pub object_index: usize, pub slot: usize, pub keyframes: Vec<Keyframe> }`, `KeyedProperty::new(object_index: usize, slot: usize, keyframes: Vec<Keyframe>)`; slot map `X→0, Y→1, ROTATION→2, SCALE_X→3, SCALE_Y→4`; any other `property` key is ignored by the runtime.
  - `AnimationPlayer::new(duration: f32, loop_mode: vbie_schema::LoopMode)`; `AnimationDef.loop_mode: vbie_schema::LoopMode`.
  - `vbie_file_load` and `WasmFile::load` call `File::from_bytes`; doc comment: "Parses `.vbie` binary or `.vbie.json` bytes (auto-detected)". `code_of` maps `UnsupportedVersion | UnsupportedFlags` → `VBIE_ERR_UNSUPPORTED_VERSION`.
- `file.rs` keeps today's multi-pass structure, switching from enum matches to `o.type_key == types::…` and `o.float(props::…)`/`o.color(props::COLOR)`/`FillRule::from_u32(o.uint(props::FILL_RULE))`.

- [ ] **Step 1: Write failing tests**
  - `golden.rs` `bounce_binary_matches_golden`: `File::from_bytes(&write_binary(&read_json(bounce)?.0))` reproduces all four `t*.bin`/`t*.txt` (no update mode for this test).
  - `instance.rs` `unanimated_property_is_ignored`: bounce plus a KeyedProperty on the Shape with `"property": "width"` and two keyframes → frame at t = 0.5 equals the frame without it.
  - `instance.rs` `artboard_size_reports_first_artboard`: `artboard_size(0) == Some((200.0, 200.0))`, `artboard_size(1) == None`.
  - `abi.rs` `load_binary_and_draw_fixture`: binary bytes via `vbie_format::write_binary` → `vbie_file_load` → frame at 0.5 == `t0500.bin`; `unsupported_flags_sets_version_error`: 16-byte header with flags 1 + `00` → null handle, error `VBIE_ERR_UNSUPPORTED_VERSION`.
- [ ] **Step 2:** `cargo test --workspace` → FAIL.
- [ ] **Step 3: Implement**; delete `p0/` and `parse_fixture.rs` (its cases now live in `tests/check.rs` and `tests/json.rs`); regenerate the header: `(cd crates/vbie-ffi && cbindgen --config cbindgen.toml --output include/vbie.h)`. `core/AGENTS.md`: `vbie-format` = "binary + JSON v1 read/write, P0 migration, registry-driven validation; depends on `vbie-schema` only".
- [ ] **Step 4: Verify**
  - `cargo test --workspace` → PASS, and `bounce_matches_golden` passes without `VBIE_UPDATE_GOLDEN`; `git status --porcelain ../fixtures/golden` → empty.
  - clippy, fmt; `cargo llvm-cov --package vbie-schema --package vbie-draw --package vbie-format --package vbie-runtime --fail-under-lines 90` → PASS.
  - `scripts/build-wasm.sh && pnpm --filter @vbie/web test` → PASS.
  - `cargo build -p vbie-ffi --release`, then in `runtimes/flutter`: `VBIE_FFI_LIB=$PWD/../../core/target/release/libvbie_ffi.dylib fvm flutter test` → PASS.
- [ ] **Step 5: Commit** `refactor(runtime): load files through vbie-format v1 from_bytes`

---

### Task 6: Debug-text rounding contract in Rust, TS and Dart

**Files:**
- Create: `fixtures/debug-num-vectors.txt`
- Modify: `core/crates/vbie-draw/src/debug.rs`, `runtimes/web/src/render/decode.ts`, `runtimes/web/test/decode.test.ts`, `runtimes/flutter/lib/src/render/debug_dump.dart`, `runtimes/flutter/test/decoder_test.dart`

**Interfaces:**
- Produces: Rust `fn num(v: f32) -> String` (module-private, used by `debug_dump`); TS `export function formatNum(v: number): string` (used by `debugDump`); Dart `String formatNum(double v)` (used by `debugDump`). Vector file: lines `<8 lowercase hex f32 bits> <expected>`, lines starting with `#` ignored.
- The contract fixes the code, so it is given exactly:

```rust
fn num(v: f32) -> String {
    let n = (f64::from(v) * 1000.0).round() as i64; // f64::round = half away from zero
    if n == 0 {
        return "0.000".to_string();
    }
    let a = n.unsigned_abs();
    format!("{}{}.{:03}", if n < 0 { "-" } else { "" }, a / 1000, a % 1000)
}
```
```ts
export function formatNum(v: number): string {
  const x = v * 1000;
  const n = Math.sign(x) * Math.round(Math.abs(x)); // Math.round alone rounds -0.5 toward +inf
  if (n === 0) return '0.000';
  const a = Math.abs(n);
  return `${n < 0 ? '-' : ''}${(a - (a % 1000)) / 1000}.${String(a % 1000).padStart(3, '0')}`;
}
```
```dart
String formatNum(double v) {
  final n = (v * 1000).round(); // half away from zero
  if (n == 0) return '0.000';
  final a = n.abs();
  return '${n < 0 ? '-' : ''}${a ~/ 1000}.${(a % 1000).toString().padLeft(3, '0')}';
}
```

- [ ] **Step 1: Write `fixtures/debug-num-vectors.txt`:**
  ```
  # f32 bits (hex) -> debug text. Shared by the Rust, TS and Dart tests.
  00000000 0.000
  80000000 0.000
  3d800000 0.063
  bd800000 -0.063
  40240000 2.563
  c0240000 -2.563
  3f880000 1.063
  3f801062 1.000
  b9d1b717 0.000
  3a03126f 0.001
  ba03126f -0.001
  3effbe77 0.500
  40490fdb 3.142
  c2480000 -50.000
  4ceb79a3 123456792.000
  ```
  (0.0625, 2.5625, 1.0625 and their negatives are exact ties; the old Rust code printed `0.062`/`2.562`/`1.062`.)
- [ ] **Step 2: Write failing tests** that read the file and assert every line: Rust `num_matches_shared_vectors` (in `debug.rs`, `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/debug-num-vectors.txt"))`, `f32::from_bits(u32::from_str_radix(hex, 16))`); TS `formatNum_matches_shared_vectors` (`new Float32Array(new Uint32Array([parseInt(hex, 16)]).buffer)[0]`); Dart `formatNum matches shared vectors` (`(ByteData(4)..setUint32(0, bits)).getFloat32(0)`).
- [ ] **Step 3:** run the three suites → FAIL (ties print the old way / `formatNum` undefined).
- [ ] **Step 4: Implement** the three functions above; replace the old `num`/`_num`. Update the `debug.rs` doc comment to state the rule.
- [ ] **Step 5: Verify** (goldens must not change): `cargo test --workspace`; `pnpm --filter @vbie/web test` and `exec tsc --noEmit` and `lint`; in `runtimes/flutter` `fvm flutter test` and `fvm dart analyze --fatal-infos` → PASS; `git status --porcelain fixtures/golden` → empty.
- [ ] **Step 6: Commit** `fix(draw): pin debug-text rounding to half away from zero in all runtimes`

---

### Task 7: `vbie` CLI, v1 fixtures, ADR-0003

**Files:**
- Create: `core/crates/vbie-cli/{Cargo.toml, src/main.rs, tests/cli.rs}`, `fixtures/bounce.vbie`, `docs/adr/0003-format-v1.md`
- Modify: `core/Cargo.toml` (member), `fixtures/bounce.vbie.json` (regenerated as v1 by the CLI), `AGENTS.md`

**Interfaces:**
- Consumes: `vbie_format::{from_bytes, write_binary, write_json, LoadReport}`, `vbie_runtime::{File, Instance, Viewport, Fit}`, `File::artboard_size`, `vbie_draw::{Encoder, decode, debug_dump}`.
- Produces: binary `vbie` (`[[bin]] name = "vbie"`, std-only argument parsing, deps `vbie-format`, `vbie-runtime`, `vbie-draw`):
  - `vbie validate <file>` → stdout `ok: <n> objects, format <major>.<minor>\n` (source version); for each non-zero count a stderr line `warning: <n> unknown types skipped` / `warning: <n> unknown properties skipped` / `warning: <n> orphaned objects dropped`; exit 0.
  - `vbie convert <in> <out>` → input auto-detected; output `*.json` → `write_json`, `*.vbie` → `write_binary`, else usage error; same warnings on stderr; prints nothing else; exit 0.
  - `vbie dump <file> --time <s> [--size WxH]` → `Instance::new(file, None, None)`, `advance(time)`, `draw` with `Fit::Contain` at `--size` or `artboard_size(0)`, stdout = `debug_dump(&decode(bytes)?)`.
  - Errors: load/convert failure → stderr `error: <FormatError/RuntimeError Display>`, exit 1; bad arguments → stderr `usage: vbie validate <file> | convert <in> <out> | dump <file> --time <s> [--size WxH]`, exit 2.

- [ ] **Step 1: Write failing tests** (`tests/cli.rs`, `std::process::Command::new(env!("CARGO_BIN_EXE_vbie"))`, temp paths under `std::env::temp_dir()` named with the process id and test name)
  - `convert_json_to_binary_matches_fixture`: `convert fixtures/bounce.vbie.json <tmp>.vbie` → bytes == `fixtures/bounce.vbie`.
  - `convert_binary_to_json_matches_fixture`: `convert fixtures/bounce.vbie <tmp>.vbie.json` → text == `fixtures/bounce.vbie.json`.
  - `convert_p0_migrates`: `convert fixtures/legacy/bounce-0.1.vbie.json <tmp>.vbie.json` → text == `fixtures/bounce.vbie.json`.
  - `dump_matches_golden`: `dump fixtures/bounce.vbie --time 0.5` stdout == `fixtures/golden/bounce/t0500.txt`; same for `bounce.vbie.json`; `--size 200x200` gives the same output.
  - `validate_reports_ok`: `validate fixtures/bounce.vbie` → stdout `ok: 13 objects, format 1.0\n`, empty stderr, exit 0.
  - `validate_warns_on_unknowns`: temp JSON with one unknown type, one unknown field, one child of the unknown object → exit 0, stderr has `warning: 1 unknown types skipped`, `warning: 1 unknown properties skipped`, `warning: 1 orphaned objects dropped`.
  - `invalid_file_exits_1`: a file containing `nope` → exit 1, stderr starts with `error: `.
  - `bad_usage_exits_2`: no args; `convert a.vbie b.txt`; `dump f --time x` → exit 2, stderr starts with `usage: `.
- [ ] **Step 2:** `cargo test -p vbie-cli` → FAIL.
- [ ] **Step 3: Implement** `main.rs` (`fn main() -> ExitCode`).
- [ ] **Step 4: Produce the fixtures with the CLI** (from `core/`):
  ```bash
  cargo run -p vbie-cli -- convert ../fixtures/legacy/bounce-0.1.vbie.json ../fixtures/bounce.vbie.json
  cargo run -p vbie-cli -- convert ../fixtures/bounce.vbie.json ../fixtures/bounce.vbie
  ```
  Expected `fixtures/bounce.vbie.json`: the P0 objects in the same order with `"version": { "major": 1, "minor": 0 }`, the `minRuntime` line, `"color": "#FF3B5BDB"`, `"duration": 1`, `"value": 3.1415927`. Examples keep working: `examples/web-gallery` copies the v1 file; `examples/flutter-gallery/assets/bounce.vbie.json` stays P0 and is migrated on load.
- [ ] **Step 5: Verify** `cargo test --workspace` (CLI tests, goldens, FFI test now reading the v1 JSON) → PASS; clippy, fmt; coverage command from Task 5 → PASS; `scripts/build-wasm.sh && pnpm --filter @vbie/web test`; Flutter native tests as in Task 5 → PASS; `git status --porcelain fixtures/golden` → empty.
- [ ] **Step 6: Docs.** `docs/adr/0003-format-v1.md` (Status: Accepted) records: registry as source of truth and the key-range table; never-renumber rule; the binary header/varuint/value contract; JSON canonical form, `null` = absent, raw-text f32 parsing, base64 bytes, P0 spellings kept so P0 → v1 migration only changes versions; skipping/counting rules, orphan dropping and optional-reference clearing; flags must be 0, minRuntime gate, any minor accepted, unknown enum values are errors; debug-text rounding rule and its domain; codegen location `core/tools/codegen`. `AGENTS.md`: status "P1a: format v1 frozen (ADR-0003)", CLI commands (`cargo run -p vbie-cli -- validate|convert|dump …`), PR checklist line "registry change = edit `spec/registry.json` + run codegen; never renumber".
- [ ] **Step 7: Commit** `feat(cli): add vbie validate/convert/dump and v1 bounce fixtures`
