# ADR-0021: Sharing without a server, templates, and variants to pick from

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The editor could only write `.vbie` files, which nobody can open without a player. A new user started from an empty
artboard, and the AI Agent made one drawing per request, so a different style meant another run and losing the first.

## Sharing (`editor/src/export/`, `editor/src/viewer/`)

- **Everything runs in the browser.** MP4 uses WebCodecs (H.264) with a small muxer of our own, GIF uses an encoder of
  our own. No dependency, no upload, no server.
- **The edited document is not touched.** `ClipPlayer` opens a second `EditorCore` on the exported bytes. A draw list
  that is never painted still carries definitions, so `ClipPlayer` keeps them for the next painted frame.
- **The web page** is one HTML file with the viewer, the WASM and the document inside. It opens from disk, offline, and
  reacts to taps. File previews in chat apps, mail and phones run no scripts and used to show a blank page, so the file
  also holds a still picture and says to open it in a browser.
- **The link** is `view.html#t=…&a=…&m=…&d=…`. The document sits in the part after `#`, which browsers do not send to
  a server. A link holds at most 30,000 characters; a document with an embedded font is larger and is shared as a page.
  Unpacking stops at 64 MB.
- A page or link finds its artboard and state machine by name, so a name that another one has first is refused.
- **A video or GIF shows everything by default**, because nobody can tap it. No taps are recorded.
  - *Every state* (`export/tour.ts`): the editor sets the inputs that a transition waits for, and the core plays the
    transition. It never forces a state: a forced state whose inputs disagree leaves again at once, and the fades would be
    missing. It also sets inputs that hold back rival transitions, or the layer would jump between two states. A branch
    without a way back starts the machine again.
  - The tour runs once unseen to find its length, then again for the recording. The same steps give the same tour.
  - A state that is out of reach, or past the limit of the format (MP4 60 s, GIF 20 s), is named in the dialog. An input
    that is bound to data keeps the value of the data, so states behind other values are out of reach. So are states that
    a condition on Entry picks: the core leaves Entry before any input can be set.
  - *All animations* plays each one for one pass. A one-shot then stays on its last pose for 0.4 s.

## Templates (`scripts/build-templates.mjs`, `editor/src/templates/`)

- Templates are generated files, like the fixtures: edit `scripts/templates/*.mjs` and rebuild. `editor/test/templates.test.ts`
  opens each one, checks that its layers are named and it moves, and makes its taps.
- They are ordinary documents. Layer names say what a part is, so people and the AI Agent can find it.
- Text needs a font, and the bundled one is 10 times the size of a template. The files hold the placeholder `$roboto`,
  which the editor fills in when it opens one.
- A template opens in its own tab. A blank tab that was never touched, chat included, is replaced.

## Variants (`start_variant`)

- The agent asks how many variants to make, 1, 2 or 3, with `ask_user` (ADR-0019), when the request is for something new
  and does not say. A change to existing work is not asked about.
- `start_variant {title}` is a gateway tool, offered when the editor sends `variants: true`. The editor sets the drawing
  so far aside and rolls the draft back, so every variant starts from the same document. The gateway and the editor
  allow three.
- **A variant is kept as its list of edits**, not as a document. Picking one rolls back and runs its edits again. Ids
  come out the same, because the core hands out the next free id. The accepted variant is one Undo step.
- A variant that does not validate cannot be set aside: the agent gets the error and fixes it. If the run breaks later,
  the finished variants are still offered. A variant whose edits no longer run is dropped, and the others stay.
- A tool that edits must be listed in `EDITS` (`editor/src/app/agent-tool-text.ts`), or its work is missing when a
  variant is shown again. A test compares that list with the core's tools.
- Share and the templates are not offered while a draft is open: both would end it.
- Variants are never applied automatically, and Quality mode skips its review pass: that pass would only see the last one.

## Consequences

- Three variants cost about three times the tokens and time of one, in the same run and under the same 128-step limit.
- Links work for other people only once the editor is hosted somewhere they can reach.
