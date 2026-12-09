import { describe, expect, it, vi } from 'vitest';
import { Ticker } from '../src/player/ticker';

function fake() {
  let cb: ((t: number) => void) | undefined;
  const calls = { raf: 0, caf: 0 };
  const t = new Ticker(
    (f) => {
      calls.raf++;
      cb = f;
      return 1;
    },
    () => {
      calls.caf++;
      cb = undefined;
    },
  );
  return { t, calls, frame: (ms: number) => cb?.(ms), running: () => cb !== undefined };
}

describe('Ticker', () => {
  it('one_raf_for_many_subscribers', () => {
    const { t, calls, frame, running } = fake();
    const a: number[] = [];
    const b: number[] = [];
    const ra = t.add((dt) => a.push(dt));
    const rb = t.add((dt) => b.push(dt));
    expect(calls.raf).toBe(1);
    frame(1000);
    expect(calls.raf).toBe(2); // re-armed once per frame
    expect([a.length, b.length]).toEqual([1, 1]);
    ra();
    expect(running()).toBe(true);
    frame(1016);
    expect([a.length, b.length]).toEqual([1, 2]);
    rb();
    expect(calls.caf).toBe(1);
    expect(running()).toBe(false);
  });

  it('dt_starts_at_zero_per_subscriber_and_clamps', () => {
    const { t, frame } = fake();
    const a: number[] = [];
    const b: number[] = [];
    t.add((dt) => a.push(dt));
    frame(1000);
    t.add((dt) => b.push(dt));
    frame(1016);
    frame(3016);
    expect(a[0]).toBe(0);
    expect(a[1]).toBeCloseTo(0.016);
    expect(a[2]).toBe(0.1);
    expect(b).toEqual([0, 0.1]);
  });

  it('removing_during_a_tick_is_safe', () => {
    const { t, frame } = fake();
    const b: number[] = [];
    let removeB = () => {};
    t.add(() => removeB());
    removeB = t.add((dt) => b.push(dt));
    frame(1000);
    expect(b).toHaveLength(1);
    frame(1016);
    expect(b).toHaveLength(1);
  });

  it('adding_during_a_tick_first_runs_next_frame', () => {
    const { t, frame } = fake();
    const b: number[] = [];
    let added = false;
    t.add(() => {
      if (!added) {
        added = true;
        t.add((dt) => b.push(dt));
      }
    });
    frame(1000);
    expect(b).toEqual([]);
    frame(1016);
    expect(b).toEqual([0]);
  });

  it('a_throwing_subscriber_does_not_starve_the_next_and_is_reported', () => {
    const reported: (() => void)[] = [];
    vi.stubGlobal('queueMicrotask', (f: () => void) => reported.push(f));
    const { t, frame } = fake();
    const b: number[] = [];
    t.add(() => {
      throw new Error('boom');
    });
    t.add((dt) => b.push(dt));
    expect(() => frame(1000)).not.toThrow();
    expect(b).toHaveLength(1);
    expect(reported).toHaveLength(1);
    expect(reported[0]).toThrow('boom');
    vi.unstubAllGlobals();
  });
});
