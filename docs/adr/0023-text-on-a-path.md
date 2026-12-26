# ADR-0023: Text on a path (format 1.11)

Status: Accepted

## Context

The editor's drawing tools lacked text that runs along a curve. Glyphs are laid out in the Rust core and sent as
outline paths, so the platform renderers do not need to know about it: the change stays in the format and the core.

## Decision

`Text` gains two properties, both since 1.11:

| Key | Name | Kind | Meaning |
|---|---|---|---|
| 508 | `textPathId` | id of a Shape, optional | The shape whose path the text follows |
| 509 | `textPathOffset` | float, default 0, can be keyed | Moves the text along, as a fraction of the path's length |

- The text stands on the shape's base path (before trim and dash), where the shape is drawn in this pose. Moving,
  turning or reshaping the shape carries the text along. The text's own position and rotation do not move it; its
  scale still sizes the letters. A constraint on either node counts, because layout runs after constraints.
- Only the first contour is used. The baseline is the path and the reading direction is the path's direction, so the
  text stands on the left of it (outside a clockwise ring). Mirroring the shape (`scaleX` -1) reverses it.
- `align` places the line at the start, middle or end of the path. `wrap`, `width` and `height` do not apply. A new
  line stands one line height further from the path.
- Each glyph cluster (a letter with its marks) turns as one, around the middle of its advance. A cluster whose middle
  is past an end of an open path is not drawn; on a closed path the text wraps around once and the rest is not drawn.
- Selection, pointer hits and `overflow: clip` use the bounds of the glyphs instead of the text box.
- A missing shape, a path without length, or a text scaled to zero leaves the text straight, as in older files.

**Cost.** A text on a path is laid out again only when its letters, its offset or the guide in the text's own space
changed by more than 0.001 units, so text and guide that move together cost and send nothing. The guides of one artboard
may hold 2,000,000 points together; texts past that stand straight.
The existing glyph and outline limits apply.

**Compatibility.** Files that store or key either property report minRuntime 1.11, so older runtimes refuse them
instead of drawing the text in the wrong place. Other files and all earlier goldens are unchanged. The first
unsupported version in tests moved from 1.11 to 1.12.

**Golden ruling:** the new fixture `text-path` (a turning ring and a moving wave) adds its own draw-list and image
goldens. No earlier golden changed. Its image tolerance is 13 permille;
losing the shortest text run still fails it.

## Alternatives

- **A Follow path constraint per letter.** It works in older runtimes but needs one Text per letter, so the text
  could no longer be edited or set at run time.
- **A draw-list command for text on a path.** Every renderer would need its own shaping, against ADR-0008.
