import { expect, it } from 'vitest';
import { motionTiming, type LumaSample } from '../src/core/motion-timing';

const SIDE = 48;

/** A white frame with a 12 px black square whose left edge is at `x`. */
function frame(time: number, x: number): LumaSample {
  const luma = new Uint8Array(SIDE * SIDE).fill(255);
  for (let y = 18; y < 30; y++) for (let dx = 0; dx < 12; dx++) luma[y * SIDE + Math.round(x) + dx] = 0;
  return { time, luma };
}

/** 2 s at 12 fps; the square moves from 4 to 32 px between 0.5 s and 1.5 s along `ease`. */
function clip(ease: (u: number) => number, after: (t: number) => number = () => 0): LumaSample[] {
  return Array.from({ length: 25 }, (_, i) => {
    const t = i / 12;
    const u = Math.min(1, Math.max(0, (t - 0.5) / 1));
    return frame(t, 4 + 28 * ease(u) + after(t));
  });
}

it('finds the move, its window and an ease-out curve', () => {
  const text = motionTiming(clip((u) => 1 - (1 - u) ** 3), SIDE, SIDE)!;
  // The last tenth of an ease-out moves under a pixel per frame, so the visible move ends early.
  expect(text).toMatch(/^Video timing \(25 samples over 2\.00 s\): motion 0\.50-1\.(2|3|4)\d s, fastest around 0\.5\d s/);
  expect(text).toContain('closest easing easeOut');
  expect(text).not.toContain('bursts');
  expect(text).toContain('y 0.38-0.63 of the frame');
});

it('tells ease-in from linear', () => {
  expect(motionTiming(clip((u) => u ** 3), SIDE, SIDE)).toContain('closest easing easeIn');
  expect(motionTiming(clip((u) => u), SIDE, SIDE)).toContain('closest easing linear');
});

it('reports a settle after the main move as a second burst', () => {
  // A small 3 px recoil at 1.75 s.
  const text = motionTiming(clip((u) => u, (t) => (Math.abs(t - 1.75) < 0.01 ? -3 : 0)), SIDE, SIDE)!;
  expect(text).toMatch(/2 bursts: 0\.5\d-1\.\d\d s \(100%\), 1\.67-1\.83 s \(\d+%\)/);
});

it('says when nothing moves and needs three samples', () => {
  expect(motionTiming(clip(() => 0), SIDE, SIDE)).toBe('Video timing (25 samples over 2.00 s): no clear motion.');
  expect(motionTiming(clip(() => 0).slice(0, 2), SIDE, SIDE)).toBeUndefined();
});

it('reads a clip with repeated frames as one move', () => {
  // A 6 fps clip sampled at 12 fps: every other sample repeats the previous frame.
  const samples = clip((u) => u).map((s, i, all) => (i % 2 === 1 ? { ...s, luma: all[i - 1].luma } : s));
  const text = motionTiming(samples, SIDE, SIDE)!;
  expect(text).not.toContain('bursts');
  expect(text).toContain('closest easing linear');
});
