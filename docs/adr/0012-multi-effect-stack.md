# ADR-0012: Format 1.6 Multi-Effect Stack

- **Date:** 2026-12-18
- **Status:** Accepted
- **Scope:** `spec/registry.json`, `vbie-schema`, `vbie-format`, `vbie-draw`, `vbie-runtime`, `vbie-raster`, `@vbie/web`, `vbie_flutter`, `@vbie/editor`

## Context

Format 1.5 introduced single scalar layer effects (`effectMode`, `effectRadius`, `effectColor`) supporting one `blur` or `glow` per node. Real UI and motion designs (e.g., neon glass buttons, elevated cards, inner-lit badges) routinely combine multiple effects on a single node—such as a drop shadow plus an outer glow plus a frosted background blur—without duplicating geometry into stacked fake glow layers.

## Decision

1. **Format 1.6 child effect objects (non-skippable `effects` group `900–999`, `since: "1.6"`):**
   - `900 DropShadow`, `901 InnerShadow`, `902 LayerBlur`, `903 OuterGlow`, `904 BackgroundBlur` as child objects of `Group`, `Bone`, `Shape`, `Image`, and `Text`, applied in file order.
   - Properties (`since: "1.6"`): `903 blurRadius` (`float`, default `8`), `904 offsetX` (`float`, default `0`), `905 offsetY` (`float`, default `4`), `906 spread` (`float`, default `0`), `907 enabled` (`bool`, default `true`), `908 effectTint` (`color`, default `#80000000`).
   - All five effect types are added to `KeyedProperty.objectId` targets so `blurRadius`, `offsetX`, `offsetY`, `spread`, and `effectTint` can be keyframed.
   - Format 1.5 scalar properties (`900 effectMode`, `901 effectRadius`, `902 effectColor`) remain fully supported and unchanged for backward compatibility; existing files never bump `minRuntime` or change draw-list bytes.
   - Because the `effects` group is non-skippable, any file using v1.6 effect objects requires `minRuntime: 1.6`; older runtimes reject it cleanly with `UnsupportedVersion`.

2. **Draw list opcode `0x15` (`OP_EFFECT_STACK_BEGIN`):**
   - `0x14` remains reserved for future mesh vertices.
   - Wire layout (little-endian, no padding): `u8 0x15`, `f32 opacity`, `u8 blend`, `u8 count (1..=8)`, followed by `count` entries of `(u8 kind, f32 sigma, f32 offset_x, f32 offset_y, f32 spread, u32 color)` where `kind` is `1=LayerBlur`, `2=OuterGlow`, `3=DropShadow`, `4=InnerShadow`, `5=BackgroundBlur`. Closed by `OP_LAYER_END (0x0D)`.
   - Hostile-input bounds enforced in emitter and every decoder/renderer:
     - `MAX_EFFECTS_PER_NODE = 8`
     - `MAX_BLUR_RADIUS = 64.0`
     - `MAX_OFFSET = 512.0`
     - `MAX_SPREAD = 64.0`
     - `MAX_EFFECT_PIXELS = 4 * 1024 * 1024`
   - Nodes using only v1.5 scalar effects continue emitting `OP_EFFECT_BEGIN (0x13)`, keeping all existing goldens byte-identical.

3. **Cross-runtime rendering semantics:**
   - `LayerBlur`: blurs layer premultiplied RGBA by `sigma`.
   - `OuterGlow`: dilates layer alpha by `spread`, blurs by `sigma`, tints with `color`, composites behind original layer (`dstOver`).
   - `DropShadow`: shifts layer alpha by `(offset_x, offset_y)`, dilates by `spread`, blurs by `sigma`, tints with `color`, composites behind original layer (`dstOver`).
   - `InnerShadow`: shifts inverted alpha `(1 - alpha)` by `(offset_x, offset_y)`, dilates by `spread`, blurs by `sigma`, masks by original layer alpha, tints with `color`, composites over original layer (`srcAtop`).
   - `BackgroundBlur`: blurs parent canvas pixels behind the layer by `sigma`, masks by the layer alpha, and composites the layer over that blurred backdrop.

## Consequences

- Designers and AI agents can author realistic glow/shadow/glass stacks on a single node without layer multiplication.
- Every runtime (`vbie-raster`, `@vbie/web`, `vbie_flutter`) shares identical caps and deterministic rendering semantics verified by `fixtures/multi-effects.vbie.json`.
