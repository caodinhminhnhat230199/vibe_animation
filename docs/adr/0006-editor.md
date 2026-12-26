# ADR-0006: Editor (P2)

Status: Accepted

## Context

P2 ships the first editor, so a designer can build an animation without a developer. It is done when a designer, starting from an empty file, can make a loading/success animation and export a `.vbie` that plays the same on Web, React and Flutter. The designers use Figma every day, so the editor copies Figma wherever Figma has an equivalent (layout, tools, shortcuts, canvas navigation, design panel) and borrows from Rive and After Effects only for the timeline, keyframes and easing.

The editor also lays the ground for the AI agent planned for P6: every change must be plain data, validated, undoable, groupable into transactions, and renderable headlessly.

P2 was built in three parts (P2a editor core, P2b drawing and properties, P2c animation and AI foundations). This ADR records the architecture and the rulings that bind later work. It stands alone: the plans and specs it was distilled from are in `docs/superpowers/`, but the task ledgers and review notes behind its rulings are not kept in the repository.

## Decision

### Architecture

- **The document lives in Rust, behind JSON commands.** `vbie-editor-core` owns the document, commands, history and queries; `vbie-editor-wasm` exposes it as JSON in, JSON or bytes out; the React app (`editor/`) is a thin shell that holds UI state and read-only snapshots only.
  - Rejected: the document in TS with the core only for preview (it duplicates validation and geometry, and the agent and CLI get no command API), and one typed wasm-bindgen method per command (every new command changes the binding, and commands stop being plain data for the agent).
- **Layering.** `vbie-editor-core` depends on `vbie-format`, `vbie-schema`, `vbie-runtime`, `vbie-draw`, `vbie-raster` (render_frame), `usvg` (SVG import) and `schemars` (command schema). No runtime crate depends on an editor crate, so the runtime WASM and `@vbie/web` do not grow. `vbie-cli` uses the core for `import-svg`.
- **Commands are primitive or compound.** Primitives are `create` (with nested `children`), `delete` (cascading to required references, and taking the interpolators only deleted keyframes used, so no delete path leaves orphans in saved files), `set`, `unset` and `move`. Compound commands (`transform`, `setSize`, `place`, `group`, `ungroup`, `duplicate`, `paste`, `addShape`, `addPath`, and the animation commands) expand in the core into primitives against the live document, so validation lives in one place and each one is one undo step. Inverses are flat-list records, so undo restores the document byte for byte.
- **Transactions and history.** `apply` outside a transaction is its own transaction; a failing command reverts the whole batch. `begin`/`commit`/`rollback` group a live gesture into one step, and repeated sets of one `(id, key)` coalesce to the first inverse. Commit validates the document; an invalid one rolls back. History is capped at **200 steps**, which bounds memory and is far beyond what a designer undoes. The agent's draft/preview/accept flow is the same mechanism.
- **Preview: full rebuild per change** (ponytail). Each document change rebuilds the runtime `File` and `Instance` of the active artboard. It is simple and always correct; an incremental rebuild per artboard is the upgrade if drags on large files lag. The viewport replays the core's own draw list, so what the designer sees is what every runtime plays.
- **Draw lists are deltas.** The first draw after a rebuild carries every `DEFINE_PATH`/`DEFINE_IMAGE`; later draws at the same animation carry only `UPDATE_PATH`s, because seeking within one animation keeps the path cache. Switching animation rebuilds the cache. This removed the per-frame resend of every path and image. `render_frame` draws a fresh instance, so its list stands alone.
- **Poses.** A pose is `(animation id | none, time)`. Draws and the geometry and property queries (`props`, `bounds`, `hitTest`, `inRect`, `snapTargets`, `shape`, `path`) take it, so in Animate mode tools and panels read what the designer sees. `copy`, `place`, `group`, `ungroup`, `duplicate` and `paste` read the base pose: they write base values, and mixing a posed read with a base write would move nodes. An unknown animation is `unknownId`; anything else that is not an animation of the first artboard is `notAnimation`.
- **The active artboard (2026-12-25; replaces “one artboard”).** `set_active_artboard` picks the artboard being edited, and the first one is active until then. Drawing, imports, paste, keyframes, bones, constraints and listeners all work on it, and the `animations` and `stateMachines` queries list what belongs to it. An animation belongs to the artboard whose objects it keys, as in the runtime; one without keys belongs to none yet, so it shows on every artboard and its first key decides. A key on a second artboard is still rejected, because the runtime would drop it. `deleteArtboard` removes an artboard with the animations and state machines that belong to it, because left behind they would belong to none and show on every artboard; component instances of it go too. The last artboard cannot be deleted, the first one becomes active, and undo opens the deleted one again. The agent's summary lists every artboard, marks the active one and leaves out the animations of the others.
- **Runtime additions are additive.** `Instance::nodes`, `seek`, `value` and `File::animation_index` are new read APIs; `new`/`advance`/`draw` output is unchanged and the P1 goldens stay byte-identical.

### Animation in the core

- **Animatable means a runtime slot**: a Float or Color property that the runtime reads, on a type it can key. One function answers it for every command. Two key times within **1e-4 s** are the same key, far below one 60 fps frame.
- **Animation commands are compound**: `addAnimation`, `deleteAnimation` (its keys' unshared interpolators go through the `delete` cascade), `setKeyframe` (finds or creates the keyed property and the key; new keys are linear; times within 1e-4 s of the ends are clamped, anything else outside `[0, duration]` is rejected), `deleteKeyframe` (an emptied keyed property goes too), `moveKeyframe` (clamped; a moved key replaces an unmoved key it lands on) and `setInterpolation` (one new interpolator per key, the old one deleted when unused). Renaming, duration, loop and speed are plain `set`s; shrinking the duration leaves later keys in place, and the runtime holds the last value.
- **Animate-mode routing is the command `keyed { animationId, time, commands }`**, not editor state. The agent sends the same command, sees it in the schema and gets identical behaviour. Inside it, a `set` on an animatable key becomes `setKeyframe` at `time`; `transform` and `setSize` read world matrices and local values at the pose and key every float they would write; everything else applies as in Design mode. It cannot nest. A matrix decomposes into rotation and scale keeping the current scale signs, with the rotation unwound towards the current one, so a turn of 180° or more stays a turn instead of keying a mirror (a flip, which changes the determinant's sign, takes the nearer rotation). The design panel's ⟳ on one node sends a `set rotation` instead of a matrix, so 0 → 360° keys a full turn. The whole batch is one undo step. The TS `EditorCore.apply` wraps every non-empty batch in `keyed` while a pose is set, so tools, LiveEdit and panels needed no change.
- **AI foundations.**
  - `render_frame(animation?, time, width, height) -> PNG` seeks a fresh instance, replays it through `vbie-raster` and encodes with tiny-skia's PNG encoder. No direct `png` dependency: tiny-skia already uses the `png` crate the lockfile pins, and a second direct pin would only duplicate it. Sizes are capped at 8192 per side and 4096² pixels in total, so an untrusted call cannot allocate hundreds of MB; time is clamped animation time (it matches `vbie render-png` for speed 1 within the duration).
  - `summary` is compact JSON for an LLM: the tree with stored properties inline, enums by name, floats to 3 decimals, keys as `[time, value, interp?]`, images as `{id, mime, bytes}` never base64.
  - `command_schema()` is derived with `schemars` (`=1.2.3`), because the schema must follow the serde attributes exactly (tagging, renames, `deny_unknown_fields`, defaults, the nested `keyed.commands`); a hand-written schema drifts silently on the next command. Cost: six small crates and a proc-macro at build time; the runtime WASM is unaffected.
- **Machine check.** `fixtures/loading-success.vbie.json` is built by a scripted list of core commands only and joins the draw-list, image and Web/Flutter conformance goldens, so "a designer can build loading/success" is checked on every runtime.

### Interaction rules (editor UI)

These keep every gesture one undo step and keep panels from fighting tools. They are binding for every new panel and tool.

- **One edit path.** Every UI change outside the canvas tools goes through `edit(run, own?)`: it pauses playback, finishes the active tool, commits every open LiveEdit but `own`, then mutates; an `EditorError` goes to the status line. Without it, an open transaction would absorb or roll back the change.
- **LiveEdit.** A field scrub, color drag, key drag or graph-handle drag is one `LiveEdit`: previews re-apply the builder from the start state (no accumulated error), commit is one step, Esc or a cancel rolls back, and every exit path (pointer-up, blur, unmount, the next press or key) closes it.
- **Mixed fields** scrub by a relative delta per object (`clamp(own + delta)`); typing sets every object.
- **Drag gate.** While a canvas drag is active only camera actions run and clipboard events are swallowed; a lost pointer-up or a window blur cancels the drag.
- **Editable-target guard.** Shortcuts, Space panning and clipboard handlers ignore inputs, so typing never triggers tools.
- **`editing` invariant.** Path edit mode is non-null only while the tool is Move and the selection is exactly that Shape, enforced in one place.
- **Selects blur after a pick**, and typed drafts latch their target on focus, so the next letter key reaches the shortcuts and a blur commit goes where the field showed.
- **Clip source identity.** A fresh clip source on every open and new document: a paste binds outside references only within the copied document.
- **Figma conventions.** Design-panel rotation uses Figma's sign; snapping (4 screen px, ⌘ disables) is UI feedback computed in TS from core boxes; new fills go under strokes; copy and duplicate do not copy keyframes, and ungroup drops the group's opacity, clip and keys.

### Animate mode, playback and timeline

- **Modes.** Design shows base values; Animate sets the pose to the selected animation and playhead, draws an orange frame and shows the timeline. Entering Animate on a document without animations creates "Animation 1" as one undo step. After every revision the app prunes the UI: a missing animation becomes the first one (or Design mode when none is left), the playhead is clamped, and selected keys keep only existing ones. `EditorCore` (TS) drops a pose whose animation left the document before it notifies, so no draw or query can fail on a stale pose; the Rust core holds no pose and takes one per call.
- **Playback** (rulings for the P2b review's M7): Enter or K play and pause (a pen session sees Enter first; blocked mid-drag); `,`/`.` step one frame. ←/→ keep nudging on the canvas, as in Figma, and step frames only while the timeline has focus. This deviates from the spec's "← and → step frames", which would fight Figma nudging.
- **No edit keys a moving playhead.** Any press, `edit()`, the mode switch and window blur pause first, and every pause snaps the playhead to the 60 fps grid within the duration, so keys always sit on frames.
- **Timeline.** Tabs, play, duration (on the frame grid, min 1/60 s), loop and speed; a ruler scaled to fit; one row per keyed property of the selected nodes. Key drags move the selection as one LiveEdit, clamped as a group so keys never collapse at an edge; ⌫ with the timeline focused deletes keys, never nodes. Keys past a shrunk duration are drawn at its end and stay editable.
- **Graph editor.** Shown when a selected key starts a segment. The type select and presets set one interpolation on every selected segment; a handle or parameter edit changes only that parameter per segment (Mixed when they differ), all in one undo step. Its builders read the segments latched at the gesture's start, because previews re-render the panel with previewed values.
- **◆ toggles.** X, Y, rotation, opacity, corner radius, fill/stroke colors, gradient stop color and position, stroke thickness, trim start/end/offset and dash/gap/offset get a ◆ in Animate mode: filled when every target has a key at the playhead, hollow accent when animated elsewhere, dim otherwise. A click on a filled ◆ deletes those keys; otherwise (also when only some targets have a key at the playhead) it keys every target's current posed value. W/H have no ◆, because they map to geometry size or scale depending on the selection; editing them still keys through `setSize`.

### Scope calls

- **SVG import** (Figma "Copy/Export as SVG", by file, drop or paste) parses with `usvg` with resolvers that read no files. Groups, paths, fills, strokes, linear/radial gradients, dashes and single-path clips are converted; masks, filters, patterns, images, text and other clips are skipped and counted in the import report. Input is capped (16 MiB, object and stop budgets) because it is untrusted.
- **Masks move to P3.** Alpha masks need a new draw-list opcode and format work on every runtime, and loading/success animations do not need them.

## Consequences

- The agent (P6) gets the same command API the UI uses, with a generated schema, transactions, `summary` and `render_frame`.
- The editor WASM is larger than the runtime's (usvg, schemars) but ships only with the authoring tool.
- Known limitations and deferred items:
  - Multiple artboards, text, bones, mesh, state machines and masks are not editable (P3/P4).
  - `place`, `group`, `ungroup` and paste write base values; keyframes on moved nodes are not rewritten, so an animated node keeps its world only at its base pose.
  - Shapes, paths and imports created in Animate mode (`addShape`, `addPath`, paste, SVG import) are placed with the base pose of their parent: under a parent that is animated at the playhead they land offset from the pointer.
  - The ⟳ field on several nodes still sends one matrix (they turn as one about the box centre), so it cannot key a full turn; on one node it turns about the node's origin, not the box centre (the same point for drawn shapes).
  - Gradient start/end/center/radius have no canvas handles; vertices cannot be converted between straight and cubic.
  - Each document change rebuilds the preview, re-queries the tree and design props, and resends images; commit validates a clone (O(n)). Fine for loading/success-sized files; incremental rebuilds are the upgrade.
  - Hit testing flattens cubics with a fixed 16 segments; key and interpolator bookkeeping scans the document per edit.
  - A pasted outside reference may bind to an id reused after a delete within one session.
  - Manual checks that automated tests cannot cover: the real File System Access pickers, the system clipboard through real ⌘C/⌘V, the macOS native color panel taking focus mid-drag, and a `devicePixelRatio` change (another display) in a real browser.

## V2 Figma JSON import

The editor and shared `import_figma` tool place each import as an editable group on the active artboard, using the first artboard when no artboard is selected. The import uses the existing edit and undo scope. The Rust importer bounds JSON input to 8 MiB, 4,096 nodes and 64 levels and maps supported geometry, paints, text, effects and auto layout to existing format objects. Multiple vector contours and geometry entries remain open in the V2 tracker.

## PSD layer import (2026-12-24)

**Insert → Import PSD layers…** turns each visible layer of a PSD into an `Image` on its own `Bone`, in one Group on the active artboard and one undo step. It exists because separated artwork (from Photoshop, an artist, or a layer-decomposition model such as See-through) already holds the parts and hidden areas that `rig_character` has to guess from outlines. The format does not change: a PSD becomes existing `ImageAsset`, `Bone` and `Image` objects.

- **Reader.** `psd.rs` in `vbie-editor-core` reads the layer records itself, with no new dependency: 8-bit RGB, raw or RLE channels, layer masks, Unicode names, folders. Folders are flattened, and their visibility and opacity pass down to the layers. PSB, other color modes or depths, and ZIP-compressed layers are refused with a message.
- **Mask rectangles** are read as canvas coordinates whatever the "relative to layer" flag says, as GIMP and psd-tools do. A Photoshop file with an unlinked mask has not been checked.
- **Placement.** Layers keep their stacking order and position, are cropped to their visible pixels on the canvas, and scale down (never up) to 80% of the artboard, at up to 2 pixels per unit.
- **Bones are flat.** A child bone draws with its parent, so nesting back hair under the face would move it in front. Every bone therefore sits directly under the Group, at its layer's center: a PSD holds no joints. Bend a layer afterwards with `mesh_image_part`.
- **Reported, not silent.** Hidden and empty layers are skipped. Blend modes (`Image` has none), clipping masks, layer effects, mask feather, folder masks and full resolution (when the image budget is short) are not applied. The toast counts each.
- **Bounds.** 64 MiB file, 8192 px canvas side, 512 records, 64 imported layers, 16 megapixels per layer and 128 per file, and the document's 8 MiB image budget. Layers may shrink to 40% of their planned side to fit that budget; past that the import fails. A worst-case 8.7 MB file (eight opaque 4096 × 4096 layers) took 0.7 s in WASM on an M2 Pro.

## Basic drawing tools (2026-12-26)

The editor gained what people coming from Figma look for first. The format and the draw list do not change.

- **`place` counts layers.** Its `index` skipped nothing before, so an effect or layout stored among a Group's children shifted the slot and a drop in the layers panel could do nothing. It now counts only the layers (Group, Bone, Shape, Image, Text, ComponentInstance), which is what the panel and the `tree` query show.
- **Arrange** (`app/arrange.ts`) composes existing commands: front and back are one `place` per parent, one step is one `place` per moved layer, flip is a `transform` that mirrors about the center of the selection's box. Select all takes the siblings of the selection, without locked and hidden layers.
- **Copy style** (`app/copy-style.ts`) reads fills, strokes and effects from the `copy` query and keeps them in memory, not on the system clipboard. Paste deletes the target's and creates the copies in one undo step, so color keyframes on the replaced paints go with them. A solid color is copied as shown at the playhead; gradients, stroke sizes and effects are copied at their base values. A Text gives and takes its color; other layers only effects.
- **Lines and arrows** are Shapes with a `PointsPath` and a 2 px stroke; the arrow head is a second path in the same Shape. It is geometry, not a stroke property, so resizing the layer stretches it.
- **Pictures** (`Editor::import_image`) become one `ImageAsset` and one `Image`, at their own size or scaled down to the artboard. The core takes a PNG or JPEG up to 4 MiB, 4 megapixels and 4096 px a side. The browser scales a larger one down first (files up to 64 MiB and 64 megapixels, read from the header before decoding), and writes every JPEG again: that applies the EXIF rotation, which not every runtime reads, and drops metadata such as the place it was taken.
- **A slow import waits.** Decoding a photo takes about a second. A picture or SVG that is ready while the user drags, draws a pen path, previews or has an agent draft open is placed afterwards, because `edit()` would cut that work short.
- **Color picker** samples the canvas, so it sees blended colors as shown, and gives an opaque color to the first solid fill (or stroke, without a fill) of each selected Shape and to Text. The cursor shows the color, because a swatch on the canvas would be sampled too; the pixel grid, bones and rulers are hidden while the tool is active for the same reason.

## Advanced drawing and motion tools (2026-12-26)

The core already had most of these as shared agent tools. The editor now gives them a hand interface through `core.callTool` and `core.referenceTool`, which run locally in WASM, so they work without a gateway. Only text on a path changes the format ([ADR-0023](0023-text-on-a-path.md)).

- **Brush** (`tools/brush.ts`) simplifies the pointer path and calls the `brush_stroke` tool. A stroke with almost no length becomes a dot.
- **Repeat** (`panels/RepeatPanel.tsx`) calls `repeat_node`. The copies are placed by moving the layer, so it refuses a layer whose position or turn is keyed in an animation the call does not copy; grouping the layer first solves that.
- **Motion blur** is a baked, keyed `LayerBlur`. A second press replaces only a blur made in the same session. `LayerBlur` has no name, so after a reload the editor cannot tell its own blur from the user's and asks the user to delete it.
- **Pixel art and Rig a picture** are dialogs that keep their unfinished work until the page is closed. Escape first ends the loop or joint in progress.
- **Weight painting** (`tools/weights.ts`) works on the vertices where they are drawn. Weights always add up to one, so a vertex with one bone cannot lose weight; the status line says to paint another bone.
- **Motion path** (`tools/motion-path.ts`) keys at the time of the dragged point, not at the playhead. Inside the selection box a key under the layer's own place is not grabbed: that press moves the layer.
- **My motions** (`core/my-motions.ts`) stores a layer's own position, turn, size and opacity keys in the browser, relative to the layer, never in the document.
- **Icons** (`spec/icons.json`) are drawn for vbie, so no third-party license applies. The agent's `place_icon` reads the same file.
- **New shapes go on the artboard.** Drawing into a selected Group never worked with the real core (it threw), so the branch is gone.
