# ADR-0019: Agent drawing styles and questions to the user

Status: Accepted (2026-12-24)

## Context

The AI Agent drew almost everything as flat shapes. Its tools had no practical way to make pixel art (one Rect per
cell) or an uneven hand-drawn line (a Stroke has one width), and its prompt taught motion but not drawing.

A run was also one-way. The agent could not ask about a choice that was the user's, and an answer in words was shown
as a failed run.

## Decision

### Drawing tools bake to plain vector shapes

No format change: every runtime already draws the result.

- **`draw_pixels`** takes rows of characters and a palette. Each color becomes one path along the grid, reusing the
  contour walk of `trace_reference`. Colors are painted from the most used to the least used, and each path also covers
  the cells painted after it, so no background shows between neighbors when edges fall between device pixels.
  An Image was rejected: all three renderers smooth scaled images, so pixels would blur.
- **`brush_stroke`** turns a centerline into a filled outline. Width follows pressure, tapers and seeded noise; the
  brushes are ink, marker, pencil and dry. The same seed gives the same line on every platform.
- **Frames.** Sprite frames and `boil` drawings are sibling Groups flipped by hold keys on opacity (`tools/flipbook.rs`),
  in a new loop or through an existing animation. The cost is one Group per drawing, so frames are capped at 16
  (`boil`: 6) and the opacity keys at 1000.
- **Checks.** On a track with only hold keys, a loop seam no larger than the track's own steps is a cut, not a
  mistake, and `quality_report` accepts rests between flips.
- **Bounds.** A sprite is at most 64 × 64 cells and 12,000 path corners over all frames. A brush call is at most 64
  strokes of 128 points and 24,000 curve segments. Colors are opaque `#RRGGBB`, because overlapping layers would show
  through a translucent one.

`ART_STYLES` in `recipes.ts` teaches vector, pixel art and hand-drawn drawing. `tests/agent_recipes.rs` runs its examples
as written. Watercolor and oil need a painted image, which no tool makes; the agent says so and offers a dry brush.

### `ask_user` is a tool call the browser answers

- The editor opts in with `askUser: true`. Older editors never see the tool. It is a gateway tool, not a core tool,
  because it does not touch the document.
- It travels as an ordinary `tool_call` and result, so the draft stays open, Escape still discards it (Stop keeps it, ADR-0022), and the
  same code serves DeepSeek and the agent apps, in both passes of Quality mode.
- The gateway checks each question (500 characters, 4 options) and allows three per run. A refused question goes back to
  the model as an error and never reaches the user.
- Without an answer in 4.5 minutes the result is `{answer: null}` and the agent chooses itself. Claude Code 2.1 drops a
  tool call after 300 s, whatever `MCP_TOOL_TIMEOUT` says (measured; SSE comments do not extend it). Progress
  notifications over SSE do, so that is the way to a longer wait if one is needed.
- Tool calls the model wrote in the same turn as a question are skipped, because it wrote them without the answer.

### An answer in words is a result

A live run that ends in words with no edit is shown as a reply (`answered`), and the draft is rolled back. With a
checklist planner, the model gets one chance to act first, in case it only announced the work. When the editor takes
questions, Quality mode skips its review pass if the build pass changed nothing. Questions, answers and closing words
are saved with the chat and sent as context for the next message.

## Consequences

- Drawn art is made of many path points: a simple stroke is about 50 objects, a detailed sprite a few hundred. Large
  scenes should keep to fewer, bigger strokes.
- A waiting question holds one of the gateway's eight run slots.

## Live progress (2026-12-25)

The chat used to list every edit command of a draft ("Set", "Set", "Create"), which told the user nothing.

- The list is gone. While the agent works, the chat streams what it says, or its thinking when it says nothing, with the
  time so far. Each step then takes those words into the step history, above the tool calls they belong to.
- The agent is told to say in one short sentence, in the user's language, what it draws or fixes next.
- Tool calls read in plain words (`app/agent-tool-text.ts`): "Draw · Animate" instead of `apply_commands (28 ops: …)`.
