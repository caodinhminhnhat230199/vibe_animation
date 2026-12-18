import type { AnimationInfo } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { pause } from './animate';

/** The playhead and, for ping-pong, its direction. */
export interface Clock { time: number; dir: 1 | -1 }
export interface WorkArea { start: number; end: number }

/** `c` after `dt` seconds of playback within `[lo, hi]`: loop wraps, ping-pong folds back, one-shot stops at an end (done). */
export function advance(
  c: Clock,
  dt: number,
  a: Pick<AnimationInfo, 'duration' | 'loop' | 'speed'>,
  work?: WorkArea | null,
): Clock & { done: boolean } {
  const step = dt * a.speed;
  const lo = work && work.start >= 0 && work.end <= a.duration && work.end > work.start ? work.start : 0;
  const hi = work && work.start >= 0 && work.end <= a.duration && work.end > work.start ? work.end : a.duration;
  const d = hi - lo;
  if (!(d > 0) || step === 0 || !Number.isFinite(step)) return { ...c, done: true }; // nothing would move
  if (a.loop === 'loop') {
    const pos = Math.max(0, Math.min(d, c.time - lo));
    return { time: lo + ((((pos + step) % d) + d) % d), dir: c.dir, done: false };
  }
  if (a.loop === 'pingPong') {
    // Unfold onto one period of 2d within [lo, hi]: forward is [0, d], backward (d, 2d).
    const pos = Math.max(0, Math.min(d, c.time - lo));
    const u = c.dir === 1 ? pos : 2 * d - pos;
    const m = ((((u + step) % (2 * d)) + 2 * d) % (2 * d));
    return m <= d ? { time: lo + m, dir: 1, done: false } : { time: lo + 2 * d - m, dir: -1, done: false };
  }
  // One-shot: a negative speed runs toward lo and stops there, forward toward hi.
  const t = c.time + step;
  return t >= hi ? { time: hi, dir: c.dir, done: true } : t <= lo ? { time: lo, dir: c.dir, done: true } : { time: t, dir: c.dir, done: false };
}

/**
 * Moves `ui.time` on every animation frame while `ui.playing`, in Animate mode, and while `anim()` (the selected
 * animation) exists. Loops within the active Work Area `[start, end]` when set. Returns stop.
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
    const work = s.workAreas?.[a.id] ?? null;
    if (last !== undefined) {
      if (s.time !== clock.time) clock = { time: s.time, dir: clock.dir }; // stepped or scrubbed meanwhile
      const next = advance(clock, (now - last) / 1000, a, work);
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
