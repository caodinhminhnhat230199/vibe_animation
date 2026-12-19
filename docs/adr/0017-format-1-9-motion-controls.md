# ADR-0017: Format 1.9 motion controls (V3 phase 2)

Status: Accepted (A1); later V3 phase 2 items append sections here.

## Context

The V3 program (`docs/AGENT-V3.md`) gives the AI Agent enough engine to turn a brief such as the padlock
Lock/Unlock (`docs/agent-v3/lock-brief.md`) into an interactive animation. Phase 1 closed the agent-side gaps
without a format change. Phase 2 adds the format features the briefs still miss, one item at a time.

## A1 — Playback speed

**Host speed.** Every player takes a playback rate that scales the `dt` of each frame: `VbiePlayer.speed`
(Web), the `speed` prop (React) and `VbieController.speed` (Flutter). Values are 0..=8; 0 holds the pose.
Out-of-range or non-finite values are ignored with a one-time warning, matching `setNumber`. This is a host
control and needs no format change; it answers the "0.5x/1x" control in the padlock brief.

**Input-driven state speed (format 1.9).** `AnimationState.speedInputId` (property 419, interaction group,
since 1.9) names a NumberInput of the same machine. The state then plays at `speed × input value`, so a file
can expose its own slow-motion or intensity control. A missing or non-number input leaves `speed` unchanged;
a non-positive product plays nothing, as a non-positive `speed` already does. The exit-time check still uses
the static `speed`.

**Compatibility.** Property 419 is in the interaction group but, like every entry added after 1.1, is not
skippable: a file that uses it reports minRuntime 1.9 and older runtimes refuse it instead of playing it at the
wrong speed. Files that do not use it are unchanged and keep their minRuntime. No existing golden changes.
The format version is now 1.9; the first unsupported version in tests moved from 1.9 to 1.10.

## A2 — Named easings and a settling spring

**Named easings (no format change).** Editor commands accept `{"type":"preset","name":…}` wherever they take an
interpolation: `easeIn`, `easeOut`, `easeInOut`, `easeInBack` (alias `anticipate`), `easeOutBack` (alias
`overshoot`) and `easeInOutBack`. The editor stores each as its CubicInterpolator, so files and runtimes are
unchanged; the back curves use y control points outside 0..1, which the runtime already allows.

**Settling spring (format 1.9).** `SpringInterpolator.settle` (property 319, bool, default false, since 1.9).
A spring runs over the segment's normalized time and jumps to 1 at its end; a soft spring could still be
moving there. With `settle`, the runtime stretches time by `D / decay`, where `decay` is the slowest decay
rate (z·w0, or the slow root when overdamped) and `D` is ln(1000) below z = 0.9 and 9.7 near and past critical
damping, so the motion is within about 0.1% of rest at the segment end and the bounciness (damping ratio) is
kept. A file that sets it reports minRuntime 1.9; others are unchanged. Time-in-seconds springs were not
added: a keyframe segment already has a duration, and stretching by it would change existing files.

## A9 — Component clocks

A ComponentInstance already plays its own state machine (`stateMachineName`, 1.8). Format 1.9 adds its clock:
`timeScale` (property 812, default 1) multiplies the parent's `dt` for that instance, and `timeOffset` (813,
default 0, clamped to 0..=60 s) starts it that many seconds in. The head start does not replay the events it
skips and is applied again after every reset. A non-positive or non-finite scale holds the component. This lets
repeated components (five sparkles, a row of loaders) run out of phase or at their own pace from one artboard.
Keyed time remapping was not added: a component's own state machine already covers switching what it plays.
Files that set either property report minRuntime 1.9.

