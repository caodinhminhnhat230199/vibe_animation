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
