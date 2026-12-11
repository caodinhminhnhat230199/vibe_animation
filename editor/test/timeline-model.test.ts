import { describe, expect, it } from 'vitest';
import { labelEvery, ticks, timeOf, xOf } from '../src/panels/timeline-model';

describe('timeline model', () => {
  it('ticks_follow_the_60fps_grid', () => {
    const one = ticks(1, 600);
    expect(one).toHaveLength(61);
    expect(one.map((t) => t.frame)).toEqual(Array.from({ length: 61 }, (_, i) => i));
    expect(one.filter((t) => t.major).map((t) => t.frame)).toEqual([0, 60]);
    const two = ticks(2, 120);
    expect(two).toHaveLength(25);
    expect(two.map((t) => t.frame)).toEqual(Array.from({ length: 25 }, (_, i) => i * 5));
    expect(two.filter((t) => t.major).map((t) => t.frame)).toEqual([0, 60, 120]);
  });

  it('time_x_round_trip', () => {
    expect(xOf(0.5, 600)).toBe(308);
    expect(timeOf(308, 600, 1)).toBe(0.5);
    expect(timeOf(310, 600, 1)).toBe(0.5); // snapped
    expect(timeOf(0, 600, 1)).toBe(0);
    expect(timeOf(10000, 600, 1)).toBe(1);
  });

  it('ticks_and_labels_stay_bounded', () => {
    expect(ticks(0, 600)).toEqual([]);
    expect(ticks(1, 0)).toEqual([]);
    expect(labelEvery(600)).toBe(1);
    expect(labelEvery(10)).toBe(3); // a 60 s animation on 600 px: every third second
  });
});
