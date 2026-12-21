# Prompt rules for the vbie AI Agent

Give this file to any agent (or person) that writes a prompt for the vbie AI Agent, in the editor's Agent panel or over
MCP. The vbie agent builds an editable `.vbie` document (shapes, groups, images, keyframes, state machine). It does not
write code. A good prompt is a numeric, named, testable brief plus the right reference files.

The limits below come from the editor and gateway code (`editor/src/core/agent-reference.ts`,
`editor/src/panels/AgentPanel.tsx`, `packages/agent-gateway/src/{providers,recipes,enhance}.ts`). If you change those,
update this file.

## 1. Hard limits

| What | Limit | What happens past it |
|---|---|---|
| Prompt text | 8,192 characters | Refused with a message (not cut). Over 2,000 chars raises reasoning effort. |
| Reference frames per run | 5 (up to 5 images, or 1 video + 1 image) | Attach is refused. |
| Videos per run | 1 (sampled into 4 frames + a timing line) | Attach is refused. |
| File size | 50 MB per file | Attach is refused. |
| File types | PNG, JPEG, SVG, video | Other types are ignored. |
| Video size | 8,192 px per side, 16 megapixels | Attach is refused. |
| What the model sees | Still image cropped to the subject, up to 1,024 px; video and SVG frames 512 px | Fine detail below that is lost to the model. |
| Small subject | Subject under 512 px on its long side | Warning: scaling up may look blurry. |
| Particles | 33 per burst | Keep counts at or below. |

## 2. Which reference to attach

Pick the row that matches the art. The agent routes each kind to a different tool, so the right file type matters more
than anything else in the prompt.

| Art | Best reference | Why |
|---|---|---|
| Logo, icon, UI glyph | **SVG** file | Imported exactly as editable groups (`import_reference_svg`). Never traced or redrawn. |
| Flat-color illustration (no gradients, no texture) | **PNG**, flat colors, clean edges | Detected as flat art and traced into crisp vector paths. |
| Character, mascot, creature, painted art | **PNG with transparent background** | Sliced into parts with joint pivots, seam feathering and bendable meshes (`rig_character`). |
| Two or more states (closed/open, idle/active) | **One image per state**, same canvas size, same framing | Parts from both are aligned to the same center and fit box, then animated between. |
| Timing or a motion path | **Short video** plus a still image for the look | The video gives duration, easing and trajectories; it is too small (512 px) to copy visuals from. |

### Image checklist

- Subject at least 1,024 px on its long side (512 px is the floor).
- Transparent or plain flat background. No baked-in drop shadow on the background.
- One subject per image, fully in frame, not cropped at the edges.
- PNG for art. JPEG only for photos. No heavy compression, watermarks, UI chrome or screenshots of a whole app.
- For characters: neutral pose, limbs apart from the body, joints visible (shoulder, elbow, hip, knee, tail base, ear
  base). Parts that overlap in the image cannot be separated cleanly.
- State images: same width and height, subject at the same position and scale; only the parts that change differ
  (see `docs/agent-v3/lock-closed.png` and `lock-open.png`).
- Name files by state: `lock-closed.png`, `lock-open.png`, `cat-idle.png`. In the prompt, refer to them in attach order
  ("image 1 = closed, image 2 = open").

### SVG checklist

- Explicit geometry: no `<use>` references, no external images or fonts, no patterns.
- Named `<g id="...">` groups for every part that moves on its own (`shackle`, `body`, `keyhole`). Group names become
  layer names.
- Few gradient stops, no long dash arrays, no deep nesting.

### Video checklist

- 1 to 4 seconds, one main motion, no cuts.
- Static camera, plain background, subject large in frame.
- Tell the agent what to take from it: "match the timing and bounce of the video", not "copy the video".

## 3. Brief structure

Write the brief in the user's language (Vietnamese is fine). Keep layer names in English. Use these headings, in order:

1. **Goal.** What it is and where it is used (app button, loading screen, onboarding mascot). Artboard size in px if
   known; never invent one when the editor already has an artboard.
2. **Elements.** Each visible part: name, shape, style, colors as `#RRGGBB`, size and position. Say which reference
   each part comes from.
3. **Pivots.** Where each moving part turns or scales from: "shackle hinges at its left base", "body squashes from its
   bottom center".
4. **Motion.** Per element and per phase: property, from and to values, start and end time (ms or s, pick one), easing,
   stagger, loop or one-shot.
5. **States and interactions.** Only when needed: state names, input (bool, number, trigger), what the user does
   (click, hover, press), transitions, and whether they are interruptible.
6. **Quality.** Smooth 60 fps, crisp edges, no gaps or overlaps at joints, one consistent style, few effects.
7. **Done when.** Two to four checks that can be seen in a render: "after a click at 0.6 s the shackle is at -22°",
   "toggling twice fast leaves no sparkle visible".

Stay under about 250 words for a simple brief. Long briefs (like `docs/agent-v3/lock-brief.md`) are fine up to the
8,192-character limit, but every line must be a requirement, not decoration.

The editor's **Enhance** button rewrites a rough request into this structure with the chosen model. Read the result
before sending it.

## 4. Words the engine understands

Using these terms maps the prompt straight onto built-in tools and recipes.

- **Easing:** `linear`, `easeIn`, `easeOut`, `easeInOut`, `overshoot` (ease-out-back), `anticipate` (ease-in-back),
  `easeInOutBack`, `spring` (say "spring that settles" when it must end exactly on the value). Keyframes default to
  ease-in-out; ask for linear explicitly when you want it.
- **Squash and stretch:** give paired values that keep area roughly constant (scaleY 0.92 with scaleX 1.06; scaleY 1.08
  with scaleX 0.95) and the contact edge as origin.
- **Rotation:** degrees, negative = counter-clockwise on screen (the agent converts to radians).
- **Effects:** draw-on lines (TrimPath), burst of copies on angles with stagger, shockwave ring (scale up while opacity
  goes to 0), shake (3-5 x keys of ±2 px within 80 ms), suck-in (scale to 0 toward the center with ease-in), sheen
  pass across a shape, motion blur on fast moves, particles (confetti, sparks, stars; ≤ 33 per burst).
- **Repeats:** ring, grid or line of copies from one source with a ripple delay (loaders, dot rings, bar rows).
- **Character motion:** presets `breathe`, `blink`, `idleSway`, `tailWag`, `earFlick`, `hop`, `nod`, `wave`;
  follow-through for tails, ears, hair, straps; bendable mesh for limbs.
- **Shape morph:** "morph outline A into outline B" (closed lock to open, icon to icon).
- **Interactions:** toggle (click switches two states, interruptible both ways), hover, press. Loops that run during
  a one-shot (twinkle, glow pulse) go on a second layer; say that they loop.
- **Speed control:** a 0.5x/1x slider is the host player's speed setting, not part of the file. To slow a state from
  inside the file, ask for a number input that drives the state's speed.

## 5. Do and don't

Do:
- Give numbers: hex colors, px, degrees, ms, scale factors, counts.
- Name every part that moves on its own and keep the name the same in every section.
- For interruptible toggles, list every effect that must reset when reversed half-way (sparkle opacity, line trim,
  ring opacity, highlight scale, shake). Otherwise effects freeze visible after an interrupt.
- Describe a rest pose: what is visible when the file loads.
- One artboard and one interaction idea per run. Refine with follow-up prompts on the same draft.

Don't:
- Ask for code (React, Framer Motion, GSAP, CSS, Lottie). Library names are fine as a style hint only.
- Ask the agent to hand-draw a detailed character when you can attach its image.
- Attach a low-res, cropped, watermarked or busy-background image and expect a sharp result.
- Ask for audio, 3D, real-time physics or camera moves. "Spring" is an easing curve here, not a simulation.
- Use vague words alone ("make it pop", "wow"). Follow each with the concrete motion that produces it.

## 6. Template

```text
Goal: <what, where it is used>. Artboard <W>x<H> px.
References: image 1 = <state/part>, image 2 = <state/part>[, video = timing of <motion>].

Elements:
- <name>: <shape/style>, <#RRGGBB>, <size>, <position>. From <reference>.
- ...

Pivots:
- <name>: <hinge or center point>.

Motion — <direction or state change> (<total ms>):
1. <phase> (<start>-<end> ms): <name> <property> <from> -> <to>, <easing>[, stagger <ms>].
2. ...

Interaction: <click/hover/press> on <name> toggles <input>; transitions interruptible; rest pose = <state>.
Loops: <name> <motion> loops while <state>, on its own layer.

Quality: 60 fps, crisp edges, no joint gaps, effects reset on reverse.
Done when:
- <visible check at a time or after an action>
- <visible check>
```

## 7. Example (short version of the padlock brief)

```text
Goal: Lock/Unlock toggle icon for a banking app. Artboard 512x512 px.
References: image 1 = lock-closed.png (rest), image 2 = lock-open.png (open pose).

Elements: body (rounded square #FF7A33, dark orange edge bottom-right, cream highlight top-left),
keyhole (#5E5A82, center), shackle (#7873A8 with light lavender outer stripe),
popLines (3 yellow-orange strokes at the shackle tip), sparkles (5 four-point stars #FFD000), shockwave (ring).

Pivots: shackle at its left base; body at bottom center; keyhole at its center.

Unlock (600 ms):
1. 0-120 ms: body scaleY 1 -> 0.92, scaleX 1 -> 1.06, easeOut; keyhole rotation 0 -> 15° -> 0.
2. 120-350 ms: shackle y up 40 px and rotation 0 -> -22°, overshoot; body scaleY 1.08 / scaleX 0.95 then spring to 1;
   highlight scale flash 1 -> 1.4 -> 1.
3. 150-600 ms: popLines draw on then retract (TrimPath); sparkles burst outward, stagger 60 ms, rotate 90°;
   shockwave scale 0.6 -> 1.6 while opacity 0.5 -> 0.
Lock (500 ms): sparkles suck in to the center; shackle rotation -22° -> 0 then down, anticipate;
at contact body squash scaleY 0.88 / scaleX 1.1 then spring back; keyhole rotation 180°; shake ±2 px in 80 ms.

Interaction: click on the lock toggles bool "open"; both transitions interruptible; rest = closed.
Loops: sparkles twinkle while open, on a second layer.

Done when:
- 0.6 s after a click the shackle is open at -22° and 5 sparkles are visible.
- Two clicks 150 ms apart end closed with no sparkle, line or ring visible.
```

## 8. Before you send

- [ ] Correct reference type for the art (SVG / flat PNG / character PNG / video + still).
- [ ] Images at least 1,024 px subject, transparent or plain background, state images aligned.
- [ ] Every moving part named, with a pivot.
- [ ] Every motion has values, times and an easing.
- [ ] Interaction, rest pose and interrupt resets stated (if interactive).
- [ ] Two to four "done when" checks.
- [ ] Under 8,192 characters, at most 5 reference frames, at most 1 video.
