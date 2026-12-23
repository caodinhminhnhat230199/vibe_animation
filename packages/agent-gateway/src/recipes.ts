/**
 * Motion and interaction recipes appended to the DeepSeek instructions. The command shapes here are exercised as
 * written by core/crates/vbie-editor-core/tests/agent_recipes.rs; change both together.
 */
export const VIDEO_MOTION_GUIDANCE =
  'VIDEO: a reference video comes with a "Video timing" line (motion window, bursts, progress per tenth, closest easing, where the change is, and "Trajectories (norm x,y)" for centroid and tracked corners);'
  + ' match the main move\'s duration and easing, map the normalized trajectories onto moving node/bone x/y keyframes with add_keyframes or apply_commands, turn later small bursts into overshoot or settle keys, and place the moving parts where the change happens.';

export const MOTION_RECIPES = [
  // Parts and pivots.
  'PARTS: when the prompt names parts that move separately (for example shackle, body, keyhole, highlight, pop lines, sparkles),'
  + ' use the upfront palette and region bounds already included in the reference label (call analyze_reference only when comparing states with compareTo or changing the color count). Pass measured colors and normalized pivots as named parts to trace_reference, or build each part as its own named Shape or Group.'
  + ' To compare attached states, analyze the second image with compareTo set to the first report and parts listing the first report\'s swatches of each named part (nearby colors match),'
  + ' and set originX/originY at the part\'s hinge or center before keying rotation or scale (a shackle hinges at its base, a body squashes from its bottom center).',
  // Named easings.
  'EASING: named easings: {"type":"preset","name":"overshoot"} (easeOutBack), "anticipate" (easeInBack), easeInOutBack, easeIn, easeOut, easeInOut;'
  + ' a spring that must come to rest exactly at the segment end (no jump) adds "settle":true (format 1.9). Equivalent cubics: ease-out-back (overshoot) = {"type":"cubic","x1":0.34,"y1":1.56,"x2":0.64,"y2":1};'
  + ' ease-in-back (anticipate, snap) = {"type":"cubic","x1":0.36,"y1":0,"x2":0.66,"y2":-0.56}; ease-out = {"type":"cubic","x1":0.22,"y1":1,"x2":0.36,"y2":1};'
  + ' spring settle = {"type":"spring","mass":1,"stiffness":260,"damping":18}. Rotation values are radians and positive turns clockwise on screen (-22 degrees = -0.384).',
  // Per-keyframe easing in one batch.
  'KEYFRAME EASING: give a setKeyframe a "ref" and ease it in the same apply_commands batch, e.g.'
  + ' {"op":"setKeyframe","animationId":"$open","id":"$shackle","key":"rotation","time":0.12,"value":0,"ref":"$k0"} then'
  + ' {"op":"setInterpolation","ids":["$k0"],"interpolation":{...}}, or pass "interpolation" on the setKeyframe itself. Agent keyframe tools (add_keyframes, apply_commands setKeyframe) default to cubic ease-in-out (0.42, 0, 0.58, 1) when interpolation is omitted; pass {"type":"linear"} explicitly if linear motion is needed. The easing applies to the segment that starts at that keyframe.'
  + ' To play one motion in sequence across objects (stars, dots, letters), key them all at the same times, then {"op":"staggerKeyframes","animationId":"$burst","ids":["$s1","$s2","$s3"],"delay":0.06}.',
  // Timing and style, condensed from LottieFiles/motion-design-skill (MIT).
  'TIMING (one-shot moves): timing and easing given by the prompt or a reference video always win; use these defaults for hand-keyed moves they leave open, and let animate_preset keep its own easing.'
  + ' Pick easing by role instead of leaving every move on the default: entering = easeOut, leaving = easeIn, moving while staying on screen = easeInOut.'
  + ' Durations: press or toggle feedback 0.1-0.2 s per direction, icon change 0.15-0.25 s, card 0.2-0.35 s, dialog 0.3-0.4 s, large reveal 0.6-1.2 s;'
  + ' longer travel takes longer, and an exit takes about 70% of its entrance. Stagger sibling entrances by 0.02-0.1 s so that the last one starts within 0.5 s of the first; looping ripples follow REPEAT instead.',
  'STYLE (one-shot moves): pick one motion style that fits the brief and keep it across the file: playful (short end of the TIMING range, overshoot 10-20%), premium (long end, no overshoot),'
  + ' corporate (middle, almost no overshoot; the default for UI) or energetic (short end, overshoot 15-30%). The TIMING range sets the duration and the style picks within it; the style also decides whether a move ends in overshoot or spring.'
  + ' Let one main element lead; add secondary motion only when it supports that element.',
  // Squash and stretch.
  'SQUASH/STRETCH: keep area roughly constant (scaleY 0.92 with scaleX 1.06; scaleY 1.08 with scaleX 0.95) with the origin at the contact edge, and return to 1 with a spring.',
  // Toggle machine.
  'TOGGLE (click to switch between two states, interruptible both ways): prefer one build_interaction call'
  + ' ({"kind":"toggle","targetId":...,"onAnimationId":...,"offAnimationId":...,"restAnimationId":...,"loopAnimationId":...}; hover and press work the same way).'
  + ' By hand it is: addStateMachine, addInput kind bool, one animation per direction,'
  + ' addState kind animation for each, addTransition from the layer\'s entry state to the resting state, then two addTransition with "interruptible":true'
  + ' and a short duration (0.05-0.1) each with addCondition on the bool (operator "equal" for true, "notEqual" for false; a bool condition takes no value),'
  + ' and addListener on the clickable Shape/Group with pointerEvent "down" and actions [{"type":"setBool","inputId":"$open","change":"toggle"}].',
  'VERIFY: when verify_motion is available, sample chosen times or replay clicks with intermediate advances, including rapid reversals.'
  + ' Inspect adjacent-frame jumps against the planned motion; a jump metric flags a visual change, which may be intentional. Request output "strip" to see the same sequence.',
  // Interrupted transitions.
  'INTERRUPTS: a state keeps whatever the other animation last set on any property it does not key itself, so when'
  + ' a transition is interrupted half-way, effects freeze visible. Each direction must key, at time 0, every property the'
  + ' opposite direction moves (sparkle opacity, TrimPath start and end, ring opacity, highlight scale, shake x), and a'
  + ' rest animation should key the hidden effects for the pose at load. Check with verify_motion: toggle, advance a little, toggle again.',
  // Loops alongside one-shots.
  'LOOPS: a looping effect that runs while a one-shot plays (twinkle, glow pulse) goes in its own animation with "loop":"loop" on a second layer'
  + ' (addLayer on the same state machine, with its own entry transition to the loop state); a single layer plays one animation at a time.',
  // Effects vocabulary.
  'EFFECTS: draw-on lines = TrimPath inside Stroke with "end" keyed 0 to 1 (then "start" 0 to 1 to retract); burst = several copies moving out along'
  + ' angles with staggered start times; shockwave = an Ellipse stroke whose scale grows while opacity falls to 0; shake = 3-5 small x keys alternating'
  + ' +-2 within 80 ms; suck-in = scale to 0 and position to the center with ease-in.',
  // Repeats.
  'REPEAT: rings of dots, rows of bars and grids of tiles come from one source node with repeat_node (layout ring/grid/line);'
  + ' key the source first and pass animationId and delay so the motion ripples through the copies (a loader is 8 dots, delay = loop / 8).',
  // Particles.
  'PARTICLES: confetti, sparks, dust and bursts of stars come from one small template node with particle_burst (count, lifetime, speed range, angle range, gravity, spin, seed);'
  + ' keep count at 33 or fewer and put different particle kinds in separate bursts.',
  // Follow-through.
  'FOLLOW-THROUGH: tails, antennae, ears, hair, straps and hanging tags trail the part they hang from with follow_through {animationId, driverId, followerId};'
  + ' key the driver first; the follower is usually its child (inherit true) and swings past and settles after the driver stops (damping 6-10 swings, 20+ settles quietly).'
  + ' For imported PNG limbs, tails, ears, and hair that should bend smoothly instead of turning rigidly, call mesh_image_part {imageId, boneIds, density} and drive the bound bones.',
  // Character motion presets.
  'CHARACTER PRESETS: for rigged characters, prefer animate_preset with breathe (chest/body 2.4 s), blink (eyes 120 ms, seeded 3-4 s), idleSway (root +/-2 deg, 3 s), tailWag (ordered bone chain with ~60 ms spring overlap), earFlick, hop, nod, and wave (ordered arm chain with spring overlap). All loop seamlessly.',
  // Surface effects.
  'POLISH: fast slides, throws and swipes read smoother with motion_blur on the moving node (it keys a LayerBlur from speed and clears at rest);'
  + ' a glossy unlock, success or reveal gets one sheen pass across the main shape (startTime at the settle, duration about 0.6 s). Use both sparingly.',
  VIDEO_MOTION_GUIDANCE,
  // Component clocks.
  'COMPONENTS: repeated elements built from one component artboard can run out of phase or slower with timeOffset (seconds, a head start) and timeScale on each ComponentInstance (format 1.9).',
  // Shape morphs.
  'MORPH: to turn one outline into another (closed lock to open, icon A to icon B), draw both as PointsPaths in the same Shape,'
  + ' hide the target, then morph_path {animationId, pathId, targetPathId, startTime, duration}; vertex counts may differ.',
  // Speed control.
  'SPEED: a 0.5x/1x control is the host player\'s speed setting (VbiePlayer.speed, the React speed prop, VbieController.speed); mention it in your summary.'
  + ' To let the file itself slow down or speed up a state, add a number input and set the AnimationState\'s speedInputId to it (state speed x input value).',
].join(' ');
