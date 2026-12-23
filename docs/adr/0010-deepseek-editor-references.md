# ADR-0010: DeepSeek and visual references in the editor

- Status: Accepted
- Date: 2026-12-17

## Context

Designers asked to test the AI editor with a DeepSeek account and use local
images and video as references. [ADR-0009](0009-ai-agent.md) keeps the editable
document and draft transaction in the browser and uses a Node gateway for
provider requests.

## Decision

The editor offers the offline planner, DeepSeek Flash and DeepSeek V4 Pro.
Flash accepts inline image inputs. V4 Pro is available for text prompts. The
generic BYOK route sends the same bounded reference frames to vision-capable
OpenAI (Responses), Anthropic (Messages), Gemini (Interactions), and custom
Responses-compatible models. The selected model must accept image input.
The browser checks JPEG, PNG and video source dimensions before decoding
frames, then downsizes references to JPEGs no larger than 512 pixels on either
side. Still images and videos can be selected with the file picker or pasted
anywhere in the AI Agent panel outside password inputs; file pastes whose plain
text only repeats the pasted filenames leave the prompt clean. The browser
requests a resized bitmap for large screenshots. Source limits are 128 megapixels
and 32,768 pixels per side for still images and 16 megapixels for video. An attached video contributes four
timestamped frames, and users can paste or attach multiple images across
existing and new selections up to the five-frame gateway cap (up to five images,
or one video plus one image) with deduplicated display names. The gateway
accepts at most five reference frames and caps the request at 1 MiB. The original media remains in the browser, and the draft
uses the same Rust tools as the offline editor. When DeepSeek uses `addText`
without a `fontId` on a document with no fonts, the editor embeds the bundled
Roboto font inside the same draft transaction.

The user can explicitly save their own DeepSeek API key in the editor origin's
browser storage (`localStorage`, either from the inline prompt card or the **AI
Settings** dialog). This storage is plaintext and specific to the browser
profile; saving a non-empty key in Settings switches from **Offline demo** to
**DeepSeek Flash** automatically so the user can start immediately. The client
sends the key only to a loopback gateway (`http://127.0.0.1:<port>` or
`http://localhost:<port>`) when generating a draft. The gateway's `/v1/agent/deepseek`
credential route enforces the configured loopback editor origin, allows
user-supplied BYOK DeepSeek requests by default (and still supports operator
kill-switch opt-out via `VBIE_AI_LIVE_ENABLED=0`), uses the key in the upstream
authorization header, excludes it from tool results and run logs, uses a fixed
upstream endpoint, rejects redirects, and never persists credentials. Meanwhile,
`/v1/agent/run` with server-held provider keys (`openai`, `anthropic`, `gemini`)
still requires `VBIE_AI_LIVE_ENABLED=1`. `GET /v1/agent/status` exposes
gateway BYOK/live availability so the Settings dialog can test local
connectivity.

The adapter uses the stateless Responses API. It feeds tool results back with
their original call IDs and keeps JSON tool outputs up to 64 KiB intact for
inspection. If DeepSeek proposes several tools in one response (up to 32
serialized calls per turn, normalizing empty argument strings to `{}`), the
gateway serializes them under a 128-step DeepSeek run budget with a 180-second
per-turn planner timeout (10-minute client run timeout), `max_output_tokens`
scaled with reasoning effort (`8192` for `none`, `16384` for `low`, `32768`
for `high`, `65536` for `max`, doubled up to `65536` on bounded `max_output_tokens`
incomplete-turn retries up to twice with a smaller-batch reminder), and
low-budget wrap-up reminders sent via `instructions` before the cap is reached.
If DeepSeek runs `validate` with `valid: true` on the final step, the gateway
completes normally; if it hits the cap while still editing, the gateway signals
`stepLimitReached` and the editor falls back to Accept/Reject review rather than
auto-applying or discarding valid work.
Gateway run logs include `errorCode` on failed runs and the editor surfaces
specific error codes. The gateway automatically retries malformed DeepSeek JSON
tool arguments (up to twice) by returning `badArguments` so DeepSeek can emit
valid JSON. When a tool call fails a recoverable editor validation error, the
editor returns the structured error with an actionable `hint` to DeepSeek, the
gateway marks any queued calls from that turn as skipped so DeepSeek can replan,
and if valid edits have already been applied and `validate` passes despite an
unrecovered late edit error, the editor leaves the draft open for Accept/Reject
review with a warning instead of auto-applying or discarding valid work.
Pasting or dropping prompt text or reference media never auto-submits; clicking **Generate &
apply** with **Auto-apply result with references** (on by default) runs the
draft and commits the validated result as one undoable step. The AI Agent tab expands into a resizable chat workspace (`420px` default,
draggable `320–680px` and persisted in `localStorage`) with a top model/settings
bar, a dedicated **AI Settings** dialog (`AgentSettingsDialog`, opened from the
toolbar or AI panel to manage the user's DeepSeek API key with show/hide and
browser removal, default model, reasoning effort, Flash visual render review,
auto-apply preference, validated loopback gateway URL + live connection test,
and Reset defaults), multi-turn persistent conversation history (restored across
reloads via `localStorage`, sending bounded prior user/assistant turns back to
DeepSeek for follow-up edits, plus **Clear**), live **Step history** log, and
a pinned bottom composer with drag-and-drop media and `⌘/Ctrl+Enter`
submission. For local development, `pnpm dev:ai` starts both the loopback
gateway and Vite editor together in one command.

To turn attached still images directly into editable scenes, the Rust core and
editor WASM expose local reference tools when a still image is attached:
- `analyze_reference`: reports dominant hex colors and the largest 32
  four-connected regions by color. Bounds are `[x, y, width, height]` in the
  reported analysis image (up to 512 pixels per side). The result includes the
  total region count and never edits the document. A uniform border background
  is removed when it leaves a visible foreground. A draft can analyze five
  references. The original image remains in the browser. Passing an earlier
  analysis as `compareTo` with named swatch groups in `parts` reports the
  union bounds of those parts in normalized coordinates for each state.
  A component of the bounds changing by more than 0.02 is reported as
  `changed`. Colors are exact measured swatches, so include both states'
  swatches if they differ. A normalized `within` rectangle selects regions
  by their centers when multiple named parts share a color.
- `trace_reference`: removes near-uniform edge backgrounds and runs median-cut
  palette quantization plus closed contour tracing to create editable vector
  groups and paths (`2–16` colors, bounded to `512×512` trace resolution and
  `40,000` segments). The agent tool simplifies pixel stair steps and fits
  bounded cubic handles. Closed holes stay editable. Isolated foreground
  contours below four analysis pixels are removed as noise, with the original
  line trace used if that would remove all artwork. The direct raster trace
  API retains its pixel-edge geometry. The agent can merge measured swatches
  into named groups with `parts`, each with an optional normalized pivot.
  The same `within` rule selects complete connected regions during tracing.
  Origin and position are written together in the same create command, so
  pivot placement does not move the source geometry.
- `import_reference_parts`: fits large stills cleanly (`768px` max side), removes
  near-uniform edge backgrounds for both automatic and polygon-outlined regions,
  slices them into transparent PNG `ImageAsset` + `Image` layers parented under
  positioned pivot `Bone`s inside the open transaction, and returns
  `{ id, width, height, parts }` so illustrated characters/mascots stay
  pixel-faithful to attached references. Local image source bytes stay in the
  browser (never uploaded to the gateway), reference edits are capped at four
  per draft within an `8 MiB` document asset budget, and `vbie mcp` omits
  host-reference tools.
  Update (2026-12-21), after imported characters looked jagged:
  - Imports downscale by area averaging (`fit_raster_smooth`) instead of
    picking one source pixel. Tracing keeps the point sample, since it wants
    the source's flat colors.
  - After the flat background is cleared, a 2 px rim gets fractional alpha
    from where each pixel lies between the background and the drawing color
    just inside it, and the background's share is removed from its color
    (`raster_matte`). The cut-out no longer has stair steps or a white fringe.
  - The browser hands the reference tools a lossless PNG of up to 1024 px
    (768 or 512 px if 1024 px would pass the 4 MiB limit). Before, they got the
    model's 512 px JPEG.
  - Runtime image filtering stays bilinear without mipmaps (ADR-0004), so the
    runtimes still match.
  Update (2026-12-21, V4 Q1), display-size fitting on import:
  - `import_reference_parts` accepts optional `fit` (`"artboard"` for the first
    artboard inset by 10% on each side, or `{"width": w, "height": h}` in
    artboard units).
  - The cut-out is smoothed with `resample_smooth` to at most `2×` its display
    size (never upscaling past the source), then sliced; Image sizes, centers,
    and bone pivots are emitted in artboard units so the group stays at scale 1
    and avoids >2:1 bilinear downscaling aliasing.
  - Omitting `fit` keeps the previous 768 px pixel-unit behavior.
  Update (2026-12-21), after parts overlapped each other and opened gaps at
  their joints:
  - Each drawing pixel now goes to exactly one part (`raster_joints::owners`).
    - A pixel one outline holds belongs to that part.
    - Where outlines overlap, a pixel deep inside the last of them belongs to
      that part. The edge band counts as contested: a quarter of the
      outline's thinner side, at most 6 px.
    - Contested pixels, and pixels no outline holds, go to whichever settled
      part reaches them across the smallest color change (a seeded
      watershed).
    - So a generous child outline gives back the parent-colored strip it
      caught, and nothing is duplicated or dropped.
  - A parent keeps underpaint beneath each child. It fills the joint disc,
    half the child's thinner side with a radius of 4 to 48 px. It also fills
    every child pixel with parent pixels on both sides in its row or column.
    The fill continues the parent's colors inward, so a turning child shows
    the parent, not a hole. Model outlines run wider than the drawing, so they
    do not bound the underpaint.
  - Update (2026-12-23): the fill is a smooth blend of the parent's main colors
    within 6 px of the hidden area (`raster_underpaint`), and also covers parts
    that hang from the child. It used to draw the nearest pixels on inward, so
    a stroke end or a scrap of background became a streak across the area.
    Outlines, their blended edges and colors on under a twelfth of that band
    are left out; a parent that is over three quarters dark there keeps its
    dark color. The hidden drawing itself stays unknown: a pattern or a color
    border beneath a child comes out as a soft gradient.
  - Update (2026-12-23): a part takes its drawn outline with it
    (`raster_ink::claim_outlines`). The rough model outline and the color
    watershed both cut through a dark stroke, so most of it stayed on the
    parent and the part moved without its outline. After `owners`, each part
    takes the ink around it from its ancestors, up to the stroke's usual
    width, also when the outline stops up to 10 px short. It must
    line three fifths of the part's edge, may not run on past the stroke, and
    may not leave an ancestor empty or be cut from an ancestor that is mostly
    ink. So an unlined part leaves the lines it touches, and a pupil or a
    collar keeps the ink around a shine or a bell. Siblings and unrelated parts give nothing up. A part
    half covered by dark surroundings, or whose outline is far off
    on one side, may still miss some of its stroke.
    That ink skips seam feathering.
  - The soft rim now takes the interior color that best matches each pixel's
    blend direction, and leaves a pixel alone when none is within 0.95 cosine.
    Taking the nearest one turned a red rim beside a blue part half
    transparent.
- `import_reference_svg` (2026-12-21) imports an attached SVG file exactly, as
  editable vector groups and paths, through the same importer as File → Import
  SVG. That importer accepts `<use>`, which agent-written SVG may not contain.
  - The browser keeps the file's text (`vector`, up to 4 MiB) and never sends it
    to the gateway.
  - The model sees a 512 px rendering, scaled up for small icons, labeled
    `SVG reference (index N): import it exactly with import_reference_svg`
    (`format: 'svg'` on the frame).
  - The raster tools get a 1024 px PNG rendering.
  - The SVG is decoded through an `<img>`, so it runs no scripts and loads
    nothing external.
  - The tool is offered only when an SVG is attached.

DeepSeek draft commands cannot duplicate subtrees until shared copy expansion
limits can be enforced over the whole browser transaction: `duplicate` is omitted
from DeepSeek's `apply_commands` tool schema while remaining enforced server-side.
Recoverable DeepSeek gateway policy rejections (undeclared/disallowed tool,
`duplicate`, or oversized render dimensions) return structured error feedback to
the model up to three consecutive times without dispatching to the browser,
keep `done.steps` aligned with browser-dispatched tool calls, and fail closed
after repeated denials or when `allowedTools` is empty. Result uploads close
their HTTP connection (`Connection: close`) and the editor client retries a
transient result-upload network error once to avoid idle keep-alive socket races
across multi-second model turns, while temporary mode transitions from
`pruneAnimation` during agent tool execution update `active.mode` instead of
self-cancelling the open draft. The AI Agent panel streams a live scrollable
**Step history** log directly in the panel and preserves both the step history
and edit summary across errors and cancellations until the user clears them or
starts a new draft.

DeepSeek Flash receives up to six draft previews per run by default as inline PNG tool results
matched to the original call IDs when **Visual render review** is enabled (the
default for Flash, or disabled per-request via `renderReview: false` in **AI
Settings**). The gateway operator can set `VBIE_AI_DRAFT_REVIEW_LIMIT` (1–12).
Only the latest two preview images remain in model context. Older results keep
their text, including any measured motion delta. The gateway checks PNGs from `render_frame` and `render_strip`
and fits them within `640` pixels per side and `131,072` pixels total (stepping
down to `512`/`65,536` only if encoded base64 exceeds `180,000` bytes). After
editing, the gateway automatically nudges DeepSeek (up to twice) if it attempts
to stop without visually inspecting with `render_frame`/`render_strip` and
running `validate`, so it compares silhouette, details, colors and motion with
the prompt and references and fixes defects first. The text path uses the PNG
length summary. NDJSON and run logs carry no PNG bytes. OpenAI, Anthropic and
Gemini can use the same previews with a vision-capable model when the gateway
starts with `VBIE_AI_RENDER_REVIEW=1`.

The gateway defaults to no reasoning effort (`none`) for DeepSeek. Users can
select `none`, `low`, `high` or `max` per-request from **AI Settings** (or an
operator can configure a fallback with `VBIE_DEEPSEEK_REASONING_EFFORT`), and
the existing stateless transcript replays reasoning items alongside tool calls.

## Video motion trajectories (Q12)

The editor reuses up to 48 grayscale samples at 128 pixels on the longest
side to estimate motion. Up to six normalized trajectories, at most 12
samples each, share the existing 2,000-character timing field. The editor
reduces sample density before dropping lower-priority tracks. DeepSeek and
both CLI modes receive guidance to map trajectories onto node or bone
keyframes. Held poses on near-uniform backgrounds use the border luma to
avoid treating a previous position as foreground. Estimates on textured
backgrounds may be affected by low contrast, camera motion, or occlusion.

## Consequences

Video supplies visual samples and timing context. Audio and frames between
samples are outside this path. Model output is an editable vbie draft and
does not add reference assets to the document or change the export format.
The offline draft path stays usable without an account.

### Curved trace coverage (V3 B1 review)

Each color layer fits its own copy of a shared edge, so adjacent layers could leave hairline seams, and specks
smaller than the contour area floor left transparent pinholes in the color around them (about 200 interior
pixels on the padlock references). Curved traces now draw each layer with a 1.5 px same-color stroke that seals
seams, and colored components under 4 pixels take the color most of their neighbors have before tracing. A
consequence: transparent holes under about 2 px close. `tests/trace_coverage.rs` asserts zero interior holes
against the pixel-exact trace on both padlock images at 8 and 16 colors. Part comparison matches each region to
the closest listed swatch within 24 RGB units, since two images quantize to slightly different palettes.


### Providers: DeepSeek and 9Router only (2026-12-20)

The owner has no OpenAI, Anthropic or Gemini keys, so those adapters, the custom OpenAI-compatible option and the
server-key live path on `/v1/agent/run` are removed; `/v1/agent/run` now runs only the offline planner. In their
place the editor offers 9Router, a local router that exposes many models through one OpenAI-compatible API
(`http://localhost:20128/v1` by default). The run carries the router's model ID, an optional key and an optional
loopback base URL through `/v1/agent/byok`. 9Router documents `/v1/chat/completions` but not `/v1/responses`, so the
gateway speaks Chat Completions to it (`src/chat-completions.ts`). The planner keeps one Responses-format
transcript for both providers: requests convert it to chat messages (tool outputs become `tool` messages and their
previews follow in one user message), and replies convert back to output items. Compaction, parallel tool calls,
malformed-argument and token-limit retries and the self-check nudges are therefore shared with DeepSeek. Reasoning
effort is not sent to 9Router, since routed models disagree on that field; review previews are on by default and
need a vision model.

### 9Router removed (2026-12-20)

9Router is removed again: the Chat Completions bridge, the `/v1/agent/9router/models` route, its base URL checks,
the editor's 9Router card, model option and saved settings. A browser that saved the `9router` model loads the
offline demo instead. Local agent CLIs (Claude Code, Codex, Antigravity) take its place beside DeepSeek; see
[ADR-0018](0018-local-agent-clis.md).
