import { describe, expect, it, vi } from 'vitest';
import { watchDpr } from '../src/viewport/dpr';

/** A window whose `matchMedia` records each query and the listeners added to it. */
function fakeWin() {
  const queries: { media: string; listeners: Set<() => void> }[] = [];
  const win = {
    devicePixelRatio: 1,
    matchMedia: (media: string) => {
      const q = { media, listeners: new Set<() => void>() };
      queries.push(q);
      return {
        addEventListener: (_: string, l: () => void) => q.listeners.add(l),
        removeEventListener: (_: string, l: () => void) => q.listeners.delete(l),
      } as unknown as MediaQueryList;
    },
  };
  return { win, queries };
}

describe('watchDpr', () => {
  it('dpr_change_rewatches', () => {
    const { win, queries } = fakeWin();
    const onChange = vi.fn();
    const dispose = watchDpr(onChange, win);
    expect(queries.map((q) => q.media)).toEqual(['(resolution: 1dppx)']);
    win.devicePixelRatio = 2;
    for (const l of [...queries[0].listeners]) l();
    expect(onChange).toHaveBeenCalledOnce();
    expect(queries.map((q) => q.media)).toEqual(['(resolution: 1dppx)', '(resolution: 2dppx)']);
    expect(queries[0].listeners.size).toBe(0);
    expect(queries[1].listeners.size).toBe(1);
    dispose();
    expect(queries[1].listeners.size).toBe(0);
  });

  it('a_throwing_on_change_still_rewatches', () => {
    const { win, queries } = fakeWin();
    watchDpr(() => {
      throw new Error('boom');
    }, win);
    win.devicePixelRatio = 2;
    expect(() => [...queries[0].listeners][0]()).toThrow('boom');
    expect(queries[1].listeners.size).toBe(1);
  });
});
