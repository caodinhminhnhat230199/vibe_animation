import { FPS, snap } from '../app/animate';

/** Track padding at both ends, px: frame 0 and the last frame stay grabbable. */
export const PAD = 8;

/** Minor tick steps in frames; the first at least 8 px apart is used (Call 10). */
const STEPS = [1, 2, 5, 10, 15, 30, 60];

/** The x of time `t` on a track of `scale` px/s. */
export const xOf = (t: number, scale: number): number => PAD + t * scale;

/** The frame-snapped time at `x`, within [0, duration]. */
export const timeOf = (x: number, scale: number, duration: number): number =>
  Math.min(duration, Math.max(0, snap((x - PAD) / scale)));

/** Ruler ticks: every `step` frames up to the duration, majors every 60 frames (one second). */
export function ticks(duration: number, scale: number): { frame: number; major: boolean }[] {
  if (!(duration > 0 && scale > 0)) return [];
  // ponytail: past 60 frames the step grows in whole seconds; labels may crowd on hour-long animations.
  const step = STEPS.find((f) => (f / FPS) * scale >= 8) ?? FPS * Math.ceil(8 / scale);
  const last = Math.floor(duration * FPS + 1e-6);
  const out = [];
  for (let frame = 0; frame <= last; frame += step) out.push({ frame, major: frame % FPS === 0 });
  return out;
}

/** Label every Nth major tick (second) so labels about 28 px wide do not overlap at `scale` px/s. */
export const labelEvery = (scale: number): number => Math.max(1, Math.ceil(28 / scale));
