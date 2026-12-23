import type { AnimationInfo, Pose } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

export const FPS = 60;

/** `t` on the 60 fps grid. */
export const snap = (t: number): number => Math.round(t * FPS) / FPS;

/** `frames` frames from `time` (snapped first), within [0, duration]. Counted in whole frames, so the end is exact. */
export const stepFrame = (time: number, frames: number, duration: number): number =>
  Math.min(duration, Math.max(0, (Math.round(time * FPS) + frames) / FPS));

/**
 * Stops playback with the playhead on the 60 fps grid and within the selected animation's duration (Call 9), so
 * later keys land on frames. `anims` is read only when playing; without the animation only the grid applies.
 * Every site that stops playback goes through here.
 */
export function pause(ui: Store<UiState>, anims: () => AnimationInfo[] = () => []): void {
  const s = ui.get();
  if (!s.playing) return;
  const duration = anims().find((a) => a.id === s.animation)?.duration ?? Infinity;
  ui.set({ playing: false, time: Math.min(snap(s.time), duration) });
}

/** Pauses, or plays from the playhead; a one-shot at its end restarts from 0 (Call 9). */
export function togglePlay(ui: Store<UiState>, a: AnimationInfo): void {
  const s = ui.get();
  if (s.playing) pause(ui, () => [a]);
  else ui.set({ playing: true, ...(a.loop === 'oneShot' && s.time >= a.duration && { time: 0 }) });
}

/** The core pose for the UI state: Animate mode with an animation selected, else base values. */
export const poseOf = (s: UiState): Pose | null =>
  s.mode === 'animate' && s.animation !== null ? { animation: s.animation, time: s.time } : null;

/**
 * Keeps the UI pointing at what the document has (Call 8): a missing animation becomes the first one (or null),
 * the playhead is clamped to its duration, and the key selection keeps only its keyframes. Without any animation the
 * mode returns to Design, unless `keepMode` (an agent draft is open and may still add one). Sets nothing when all hold.
 */
export function pruneAnimation(ui: Store<UiState>, anims: AnimationInfo[], keepMode = false): void {
  const s = ui.get();
  const a = anims.find((x) => x.id === s.animation) ?? anims[0];
  const ids = new Set(a ? [...a.properties.flatMap((p) => p.keyframes.map((k) => k.id)), ...a.events.map((e) => e.id)] : []);
  const next = {
    animation: a?.id ?? null,
    time: a ? Math.min(Math.max(s.time, 0), a.duration) : 0,
    keys: s.keys.filter((k) => ids.has(k)),
    playing: s.playing && a !== undefined,
    mode: a || keepMode ? s.mode : 'design' as const, // no animation left: back to Design (ruling)
  };
  if (next.animation !== s.animation || next.time !== s.time || next.keys.length !== s.keys.length || next.playing !== s.playing
    || next.mode !== s.mode) ui.set(next);
}
