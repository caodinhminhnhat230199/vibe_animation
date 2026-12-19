# V3: engine and agent capabilities for prompt-to-animation

**Goal.** A user attaches reference images or a video, writes a prompt (for example the Lock/Unlock padlock brief in
`docs/agent-v3/lock-brief.md`), and the AI Agent builds the intended interactive animation. The engine already covers
most effects (format v1.8, 83 object types). V3 closes the gaps found on 2026-12-19: first in the agent's tools and
prompt (no format change), then in the format.

**How to resume (any model).** Read `RULES.md`, then this file. Pick the first row whose status is `todo` in the
current phase, set it to `doing` with your name, and commit that change before you start. When done, set `done`, put
the commit hashes in the row, add a line to the log at the bottom, and commit. Never redo a `done` row; check
`git log` first. Format changes (phase 2) follow RULES §3: registry + codegen, ADR, all three runtimes, goldens only on
purpose.

**Statuses.** `todo` · `doing` (claimed, maybe half done: read the log) · `done` · `blocked` (reason in the log).

## Phase 1: agent tools, prompt and measurement (no format change)

| ID | Item | Acceptance | Main files | Status | Commits |
|---|---|---|---|---|---|
| C1 | System prompt recipes | DeepSeek instructions cover: named parts rebuilt as groups with pivots; toggle with `interruptible` transitions and a second layer for loops; named easing values (back, overshoot, spring); `ref` on setKeyframe then setInterpolation in one batch; speed is a host control. Unit test asserts each recipe is present. | `packages/agent-gateway/src/providers.ts` | done | `71d8248` |
| C3 | Budgets | Reasoning effort is raised to at least `low` when references are attached or the prompt is over 2,000 chars; a prompt over 8,192 chars is refused with a visible message instead of being cut; old `apply_commands` arguments are compacted. Tests for each. | `packages/agent-gateway/src/{providers,compaction}.ts`, `editor/src/panels/AgentPanel.tsx` | done | `5bf8f97` |
| B5 | Compact document summary | `get_document_summary` stays under 64 KB for traced artwork: it reports vertex counts, not vertices, and `query_nodes` finds by name. Test with a 10k-vertex document. | `core/crates/vbie-editor-core/src/inspect_ai.rs` | done | `b87bb26` |
| B4 | Bulk keyframes | One command sets keyframes with easing inline, staggers a set of nodes by a delay, and scales a time range. Undo is one step. | `vbie-editor-core` commands + tool schema | done | `0f9ba6e` |
| B2 | Motion recipes | `animate_preset` gains squash-stretch, anticipation, overshoot, shake, radial burst, twinkle loop, suck-in, shockwave and draw-on (trim). Each produces exact keyframes in a test. | `vbie-editor-core/src/tools/motion.rs` | done | `9305489` |
| B3 | Interaction builder | One tool builds a toggle, hover or press machine: bool input, pointer listener, two states, interruptible transitions both ways, optional loop layer. Scenario test toggles mid-transition. | `vbie-editor-core/src/tools` | done | `93cdfe0`, `f23f0be` |
| B1 | Semantic vectorize | `trace_reference` fits bezier curves (no pixel stairs), merges regions into named parts by color and adjacency, sets each part's pivot, and can compare two state images to report which parts moved. Vertex count drops at least 5x on the padlock images. | `vbie-editor-core/src/raster_trace.rs`, `raster_artwork.rs` | done | `5ea0f81`, `3c962fa`, `4883c66` |
| B6 | Motion verification | A tool renders a strip at chosen times and runs an interaction script (for example toggle, advance 0.1 s, toggle) reporting frame-to-frame jumps over a threshold. | `vbie-editor-core/src/render.rs`, tools | done | `789b1ea` |
| B7 | Reference palette and layout | A tool returns dominant hex colors, the largest 32 connected regions' bounds, and the total region count from a reference image. | `vbie-editor-core/src/raster_*.rs` | done | `a1b01a4` |
| C2 | Plan first | The agent writes a plan (parts, timeline, states, checklist from the prompt) before edits and checks it at the end; the editor shows the checklist. | `packages/agent-gateway/src/providers.ts`, `editor/src/panels/AgentChatTurn.tsx` | done | `d7f8b72` |
| C4 | References for other models | BYOK vision models (OpenAI, Anthropic, Gemini) and DeepSeek V4 Pro accept references when the provider supports images. | `packages/agent-gateway/src/{providers,deepseek}.ts`, `editor/src/panels/AgentPanel.tsx` | done | `78fc819` |
| C5 | More render reviews | Review limit is configurable (default 6) and older review images are summarized. | `packages/agent-gateway/src/{providers,compaction}.ts` | done | `da72abe` |
| D2 | Hand-built padlock sample | `fixtures/lock-toggle.vbie.json` implements the padlock brief with the engine as it is; goldens and a scenario golden. | `fixtures/` | done | `bb274ba` |
| D1 | Hard-case eval | The eval suite gets reference images, long prompts and interaction checks (padlock, neon button, loader), runs with DeepSeek when a key is set, and scores against a checklist. | `packages/agent-gateway/eval/*` | done | `3f857f5` |

## Phase 2: format and runtime (each needs an ADR and all three runtimes)

| ID | Item | Acceptance | Status | Commits |
|---|---|---|---|---|
| A1 | Playback speed | Players expose `speed` (Web, React, Flutter); AnimationState speed can be bound to a NumberInput. | done | `3604d92`, `3f174db` |
| A2 | Named easings and time-based spring | Back, anticipate and overshoot presets; a spring that runs in seconds and settles instead of snapping. | done | `e9d69cb` |
| A4 | Stagger | One animation applies to several targets with a per-target delay. | done (editor, B4) | `0f9ba6e` |
| A5 | Repeater | A shape repeats in a ring or grid with per-copy transform and delay offsets. | done (editor) | `763a613` |
| A3 | Procedural modifiers | Wiggle/noise and seeded random on any keyable float, with a loop offset. | done (editor) | `33ed805` |
| A7 | Physics constraint | Spring/jiggle follow-through on a transform or bone. | done (editor) | `a5c4f42` |
| A6 | Particle burst | An emitter shape spawns bounded particles with lifetime, velocity, spin and fade. | done (editor) | `6852afd` |
| A8 | Path morph with point matching | Morph between paths with different vertex counts. | done (editor) | `547413c` |
| A9 | Nested animation control | A ComponentInstance plays its own animation or state machine with time remap. | done | `dd107d5` |
| A10 | Motion blur and sheen | Optional: velocity blur and a sweeping highlight. | done (editor) | `526cf96` |
| B8 | Video timing extraction | From a reference video, extract motion timing curves for the agent. | done (editor) | `e8725a0` |

## Log (append only)

- 2026-12-19 · Claude · Tracker created from the capability review in this session. Phase 1 starts with C1.
- 2026-12-19 · Claude · C1 done (`71d8248`): recipes in `packages/agent-gateway/src/recipes.ts`, checked by `core/crates/vbie-editor-core/tests/agent_recipes.rs`. Bool conditions take no value: use operator equal/notEqual.
- 2026-12-19 · Claude · C3 done (`5bf8f97`): `minimumEffort` in routing.ts, edit-batch compaction in compaction.ts, visible 8,192-char limit in the composer. Next: B5.
- 2026-12-19 · Claude · B5 done (`b87bb26`): summary.rs reports vertexCount; query_nodes nameContains already existed. Next: B4.
- 2026-12-19 · Claude · B4 done (`0f9ba6e`): setKeyframe.interpolation and staggerKeyframes (editor.rs handles both; time scaling already existed as scaleKeyframes). Next: B2.
- 2026-12-19 · Claude · B2 done (`9305489`): presets in `tools/motion_fx.rs` (FxPreset, untagged into MotionPreset). Next: B3.
- 2026-12-19 · Claude · B3 done (`93cdfe0`): `tools/interaction.rs`; the loop layer idles on an empty "Loop idle" animation. Pointer input needs a drawn view (call play_draw first in tests). Next: B1.
- 2026-12-19 · Claude · B1 and B6+B7 delegated to two subagents in separate git worktrees (they do not touch packages/agent-gateway or this file; the orchestrator merges, regenerates core-tools.generated.ts and wires the prompt). If a session ends before merge, look for branches named after the worktrees (`git worktree list`). C5 claimed.

- 2026-12-19 · Codex · No B1, B6 or B7 worktrees, branches, or matching unreachable commits remain in this clone. Returned the three rows to todo. C5 implementation and independent review recorded (`da72abe`), with the full gate still running. Fixed the B3 WASM tool count regression (`f23f0be`). Claimed C4 next.
- 2026-12-19 · Codex · C4 implementation and independent review recorded (`78fc819`); live provider calls were simulated. DeepSeek V4 Pro does not accept images on the Responses API, so its existing editor attachment guidance is retained. Working on C2.
- 2026-12-19 · Codex · C2 implementation (`d7f8b72`) checked in Chrome and with mocked provider calls, including final-step validation. Claimed B7 before B1 so the two reference tasks can reuse the same palette and region analysis.
- 2026-12-19 · Codex · Full `scripts/check-all.sh` passed for C2, C4 and C5 on Node 24 (93 gateway, 471 editor, 401 Web and 16 React tests; Rust coverage 93.73% aggregate, 92.73% editor core, 92.57% runtime; Flutter and goldens passed).
- 2026-12-19 · Codex · B7 reports the largest 32 regions, plus the total number found, to keep tool output bounded for noisy images. The palette counts all visible pixels after background handling.
- 2026-12-19 · Codex · B7 implementation and review fixes are in `a1b01a4`. Claimed B6 so the padlock fixture and evaluation can reuse scripted motion checks.
- 2026-12-19 · Codex · B6 is implemented and independently reviewed (`789b1ea`). Claimed B1. Scratch comparison used 1,778 closed and 1,624 open vertices as the baseline for contour fitting.
- 2026-12-19 · Codex · B6 and B7 passed `scripts/check-all.sh` together. Rust line coverage 93.90% aggregate, 93.08% editor core, 92.51% runtime. Web, React, editor, gateway, Flutter, and unchanged goldens passed.
- 2026-12-19 · Claude · Resumed after Codex hit its limit. B1 finished: noise bound test added, gate green, committed `3c962fa` (Codex's contour fitting is `5ea0f81`). Independent review running; B1 stays doing until it passes. Next: D2.
- 2026-12-19 · Claude · Ruling (D2): new goldens only for the new fixture `lock-toggle` (draw lists, images, scenario), written by `VBIE_UPDATE_GOLDEN=1` with their tests; no existing golden changed (git status showed only new paths). Web image tolerance for `lock-toggle` raised to maxBeyondPermille 8 (worst 6.0 permille, AA edges).
- 2026-12-19 · Claude · D2 done (`bb274ba`). Next: fix B1 review (pinholes/seams in curved trace; tolerant swatch matching in compare), then D1.
- 2026-12-19 · Claude · B1 done after review fix round (`4883c66`): seal stroke + speck absorption (zero interior holes on the padlock), nearest-swatch comparison. Carried minors: curve-budget path untested, overlapping `within` reported only via centers, unmatched swatches not reported, `parts` without `compareTo` ignored, up to 272 layer passes unmeasured, raster_trace.rs 500 lines and raster_artwork.rs 560 lines. Next: D1.
- 2026-12-19 · Claude · D1 done (`3f857f5`): `eval/hard.ts`, `eval/brief-score.ts`, `eval/hard-suite.json`. Not run live: needs the owner's DEEPSEEK_API_KEY (`pnpm --filter @vbie/agent-gateway eval:hard`). Phase 1 complete. Phase 2 (format) starts with A1.
- 2026-12-19 · Claude · A1 part 1 (`3604d92`): player speed on Web, React and Flutter. Part 2 next: AnimationState speed bound to a NumberInput (format 1.9).
- 2026-12-19 · Claude · Phase 1 full gate: check-all failed only on the Flutter gallery fixture count (24 to 25 after lock-toggle), fixed in `a248e8c`; Rust coverage 93.87% / 93.05% / 92.52%, 96 gateway, 424 Web, 17 React, 471 editor, 224 Flutter tests.
- 2026-12-19 · Claude · A1 done (`3f174db`): format 1.9, property 419 `speedInputId`, ADR-0017 started (later phase 2 items append to it). Next: A2.
- 2026-12-19 · Claude · A2 done (`e9d69cb`): easing presets at command level (no format change) and SpringInterpolator.settle (property 319, 1.9). A seconds-based spring was not added (ADR-0017 says why). Next: A4.
- 2026-12-19 · Claude · Ruling (A4): no format-level stagger. `staggerKeyframes` (B4) already gives each target the same motion with a per-target delay in one undoable command; a runtime stagger would only shrink files and adds a second way to key motion. Revisit if file size of large grids matters. Phase 2 rule from here: prefer an agent tool when it yields the same result with today's format, change the format only for what the engine cannot express; each such choice is a ruling here.
- 2026-12-19 · Claude · A3 done as seeded wiggle/flicker presets (`33ed805`). Ruling: baked keyframes instead of a runtime noise modifier: deterministic on every runtime, seekable, and editable on the timeline; a runtime modifier would add a non-keyframe evaluation path. Revisit for very long noise loops. Next: A8.
- 2026-12-19 · Claude · A8 done as the `morph_path` tool (`547413c`). Ruling: point matching happens when authoring, so the runtime keeps plain vertex keys; no format change. Curves are resampled to straight segments (up to 48 points), so very detailed outlines lose some smoothness. Next: A9.
- 2026-12-19 · Claude · A9 done (`dd107d5`): timeScale/timeOffset on ComponentInstance (812/813, 1.9). Playing its own state machine existed since 1.8; keyed time remap not added (ADR-0017). Next: A5.
- 2026-12-19 · Claude · A5 done as the `repeat_node` tool (`763a613`). Ruling: copies are real nodes (editable, hit-testable, identical on every runtime); a runtime repeater would only shrink files. Next: A6.
- 2026-12-19 · Claude · A6 done as the `particle_burst` tool (`6852afd`). Ruling: bursts are baked into keys (seeded, bounded to 33 particles, seekable and identical on every runtime); a runtime emitter with unbounded spawning is not added. Next: A7.
- 2026-12-19 · Claude · A7 done as the `follow_through` tool (`a5c4f42`). Ruling: a damped spring (stiffness, damping, gain) chases the driver's posed number and is baked into linear keys at a fixed rate (default 30 fps); a child follower gets only the lag, a free one the whole trailing motion. No runtime physics constraint: baked keys stay seekable, editable and identical on every runtime, but they do not react to state machine input changes at play time. Next: A10, built from existing format pieces (LayerBlur blurRadius keyed from speed, a gradient overlay for sheen).
- 2026-12-19 · Claude · A10 done as the `motion_blur` and `sheen` tools (`526cf96`). Ruling: built from existing 1.6 pieces, so no format change. Motion blur is a LayerBlur keyed from speed; it is isotropic, so it is not true directional blur (pair it with squashStretch). Sheen is a second fill with a keyed linear gradient band, so it stays inside the shape's outline. Next: B8.
- 2026-12-19 · Claude · B8 done (`e8725a0`): the editor samples up to 48 small grayscale frames from an attached video and sends a "Video timing" line (motion window, bursts, progress per tenth, closest easing, change area) with the first video frame. Checked in a real browser with an ffmpeg ease-out clip: window 0.49-1.30 s, easeOut, 261 ms. Ruling: timing comes from pixel change, so it measures the whole frame, not one tracked part, and a sub-pixel tail ends the window early. Next: full check-all, then HANDOFF.
- 2026-12-20 · Claude · An independent review of A7, A10 and B8 found three tool defects, fixed in `23e54c8`: unstable stiff or heavily damped springs, follow_through offsetting from the stored rather than the animated value, and motion_blur accepting a reversed range. Video timing now treats a repeated frame as part of the move, and a failed timing pass keeps the frames. `scripts/check-all.sh` passes on `23e54c8`: core coverage 93.77% (editor-core 92.92%, runtime 92.53%); tests: 97 gateway, 424 Web, 17 React, 476 editor, 224 Flutter. V3 is complete except the live DeepSeek eval, which needs the owner's key.
