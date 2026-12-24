# ADR-0022: Steering the agent, a style of your own, ready-made motions and sound

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The core could do more than people could reach. Motion presets were agent tools only. A request could not be corrected
while the agent drew, and Stop threw the drawing away. Colors, a font and a rhythm had to be told again for every file.
Several tools drew on the first artboard, whichever one was open. An exported video was silent.

The document format does not change in any part of this.

## The active artboard

New content, keys, rigs, listeners and the agent's queries go to the artboard that is open (ADR-0006, ADR-0009). An
animation belongs to the artboard of its first key that resolves, as in the runtime; one without keys shows on each.

## Ready-made motions (`panels/motion-presets.ts`, `MotionPanel.tsx`)

- The panel calls the tools the agent has (`animate_preset`, `sheen`, `particle_burst`, `follow_through`, `morph_path`),
  so a preset is written once.
- One press is one Undo step. It uses the selected animation from the playhead and lengthens it when needed, or makes one.
- A button that cannot work is disabled and its tooltip says why. That check runs on each move of a drag, so it does not
  read the shapes of a layer with more than 32 of them; the press checks those.

## Steering (`app/agent-draft.ts`)

- A message sent while the agent works waits for the next tool result and travels in it as `userMessage`. No new
  endpoint is needed, and it works the same for DeepSeek and the agent apps. The agent reads it only when it calls a
  tool; text it never read goes back to the composer.
- It goes only into results that are JSON objects and that the gateway does not later replace to save context.
- Stop ends the run and leaves the draft up for Accept or Reject. Escape still discards, and so does Stop when nothing
  has been drawn.
- Accept refuses a document that does not validate. Stop therefore goes back to the last step that did, by running the
  recorded steps again, as for a variant (ADR-0021).

## My style (`core/my-style.ts`)

- Colors, a font, a tempo and notes live in this browser, not in the document or the gateway: they belong to the person.
- The colors are offered in every color picker, the font starts new text in a file without fonts, and the tempo scales
  the time and strength of ready-made motions.
- The agent gets the style as one line in front of the request. A switch turns that off. It counts against the request's
  length limit.

## Constraint handles (`tools/constraint-handles.ts`)

- The selected node shows a handle for a constraint's distance, path offset and angle. Alt reaches what is under one.
- The `pathSamples` query returns 129 points at equal steps of the path offset, computed by the runtime's own path
  measuring. The editor would otherwise repeat the arc-length code, and the handle would drift from the result.
- An angle, and an offset on a closed path, can go round more than once, so they can be keyed as whole turns.

## Sound (`export/audio.ts`)

- A sound is picked in the Share dialog for one MP4. It is not part of the document: the runtimes play no sound.
- WebCodecs encodes AAC and our own muxer writes a second track. An edit list skips the 2112 samples of silence that the
  encoder puts first (measured in Chrome on macOS), and stops the sound with the picture. The last 0.05 s fade out.
- A browser without an AAC encoder says so before it renders. Files over 50 MB are refused, because a sound is decoded
  whole.

## Consequences

- Clearing the browser's data loses My style.
- An encoder with another delay would put the sound a few hundredths of a second off.
