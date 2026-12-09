import { describe, expect, it } from 'vitest';
import { createStore } from '../src/store/store';

describe('store', () => {
  it('set_merges_and_notifies', () => {
    const s = createStore({ a: 1, b: 2 });
    let n = 0;
    s.subscribe(() => n++);
    s.set({ a: 3 });
    expect(s.get()).toEqual({ a: 3, b: 2 });
    expect(n).toBe(1);
    s.set((x) => ({ b: x.b + 1 }));
    expect(s.get().b).toBe(3);
  });

  it('unsubscribe_stops_notifications', () => {
    const s = createStore({ a: 1 });
    let n = 0;
    const off = s.subscribe(() => n++);
    s.set({ a: 2 });
    off();
    s.set({ a: 3 });
    expect(n).toBe(1);
  });
});
