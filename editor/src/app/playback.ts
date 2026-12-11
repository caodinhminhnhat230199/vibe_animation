import type { AnimationInfo } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { pause } from './animate';

/** The playhead and, for ping-pong, its direction. */
export interface Clock { time: number; dir: 1 | -1 }

/** `c` after `dt` seconds of playback: loop wraps, ping-pong folds back, one-shot stops at an end (done). */
export function advance(c: Clock, dt: number, a: Pick<AnimationInfo, 'duration' | 'loop' | 'speed'>): Clock & { done: boolean } {
  const d = a.duration;
  const step = dt * a.speed;
  if (!(d > 0) || step === 0 || !Number.isFinite(step)) return { ...c, done: true }; // nothing would move
  if (a.loop === 'loop') return { time: (((c.time + step) % d) + d) % d, dir: c.dir, done: false };
  if (a.loop === 'pingPong') {
    // Unfold onto one period of 2d: forward is [0, d], backward (d, 2d).
    const u = c.dir === 1 ? c.time : 2 * d - c.time;
    const m = ((((u + step) % (2 * d)) + 2 * d) % (2 * d));
    return m <= d ? { time: m, dir: 1, done: false } : { time: 2 * d - m, dir: -1, done: false };
  }
  // One-shot: a negative speed runs toward 0 and stops there, so at 0 it is done at once.
  const t = c.time + step;
  return t >= d ? { time: d, dir: c.dir, done: true } : t <= 0 ? { time: 0, dir: c.dir, done: true } : { time: t, dir: c.dir, done: false };
}

/**
 * Moves `ui.time` on every animation frame while `ui.playing`, in Animate mode, and while `anim()` (the selected
 * animation) exists. Anything else, a one-shot's end and a window blur set `playing: false`. Returns stop.
 * The playhead runs free between frames; `pause` puts it back on the 60 fps grid. Ping-pong restarts forward on every
 * resume (the direction is not kept across a pause).
 */
export function startPlayback(ui: Store<UiState>, anim: () => AnimationInfo | undefined): () => void {
  let clock: Clock = { time: ui.get().time, dir: 1 };
  let last: number | undefined;
  let raf = 0;
  const tick = (now: number) => {
    const s = ui.get();
    const a = s.playing && s.mode === 'animate' ? anim() : undefined;
    if (!a) {
      if (s.playing) ui.set({ playing: false });
      return;
    }
    if (last !== undefined) {
      if (s.time !== clock.time) clock = { time: s.time, dir: clock.dir }; // stepped or scrubbed meanwhile
      const next = advance(clock, (now - last) / 1000, a);
      clock = next;
      ui.set({ time: next.time, ...(next.done && { playing: false }) });
      if (next.done) return;
    }
    last = now;
    raf = requestAnimationFrame(tick);
  };
  const blur = () => pause(ui, () => { const a = anim(); return a ? [a] : []; });
  window.addEventListener('blur', blur);
  raf = requestAnimationFrame(tick);
  return () => {
    cancelAnimationFrame(raf);
    window.removeEventListener('blur', blur);
  };
}
