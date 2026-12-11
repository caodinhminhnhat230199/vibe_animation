import type { AnimationInfo, Pose } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

export const FPS = 60;

/** `t` on the 60 fps grid. */
export const snap = (t: number): number => Math.round(t * FPS) / FPS;

/** `frames` frames from `time` (snapped first), within [0, duration]. Counted in whole frames, so the end is exact. */
export const stepFrame = (time: number, frames: number, duration: number): number =>
  Math.min(duration, Math.max(0, (Math.round(time * FPS) + frames) / FPS));

/** The core pose for the UI state: Animate mode with an animation selected, else base values. */
export const poseOf = (s: UiState): Pose | null =>
  s.mode === 'animate' && s.animation !== null ? { animation: s.animation, time: s.time } : null;

/**
 * Keeps the UI pointing at what the document has (Call 8): a missing animation becomes the first one (or null),
 * the playhead is clamped to its duration, and the key selection keeps only its keyframes. Sets nothing when all hold.
 */
export function pruneAnimation(ui: Store<UiState>, anims: AnimationInfo[]): void {
  const s = ui.get();
  const a = anims.find((x) => x.id === s.animation) ?? anims[0];
  const ids = new Set(a?.properties.flatMap((p) => p.keyframes.map((k) => k.id)));
  const next = {
    animation: a?.id ?? null,
    time: a ? Math.min(Math.max(s.time, 0), a.duration) : 0,
    keys: s.keys.filter((k) => ids.has(k)),
    playing: s.playing && a !== undefined,
  };
  if (next.animation !== s.animation || next.time !== s.time || next.keys.length !== s.keys.length || next.playing !== s.playing) ui.set(next);
}
