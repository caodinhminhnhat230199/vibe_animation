import { describe, expect, it } from 'vitest';
import type { AnimationInfo } from '../src/core/types';
import { eventRow, keysAt, keysIn, labelEvery, rows, snapDelta, ticks, timeOf, xOf } from '../src/panels/timeline-model';

const linear = { type: 'linear' } as const;
// bounce.vbie.json's animation, plus a Rect width row on the Box (id 2).
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [
    { id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: linear }, { id: 10, time: 1, value: 160, interpolation: linear }] },
    { id: 11, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'rotation', keyframes: [
      { id: 12, time: 0, value: 0, interpolation: linear }, { id: 13, time: 1, value: 3.14, interpolation: linear }] },
  ],
  events: [],
};
const WIDTH = { id: 14, objectId: 3, nodeId: 2, objectType: 'Rect', key: 'width', keyframes: [] };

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

  it('rows_for_the_selection', () => {
    const keys = (r: { keys: unknown[] }) => r.keys;
    const two = rows(BOUNCE, new Set([2]));
    expect(two.map(({ id, label }) => ({ id, label }))).toEqual([{ id: 8, label: 'y' }, { id: 11, label: 'rotation' }]);
    expect(keys(two[0])).toEqual([{ id: 9, time: 0 }, { id: 10, time: 1 }]);
    expect(rows(BOUNCE, new Set())).toHaveLength(2);
    expect(rows(BOUNCE, new Set([99]))).toEqual([]);
    expect(rows({ ...BOUNCE, properties: [WIDTH] }, new Set([2]))[0].label).toBe('Rect width');
    const other = { ...WIDTH, id: 30, objectId: 4 }; // a second Rect of the same node
    expect(rows({ ...BOUNCE, properties: [WIDTH, other] }, new Set()).map((r) => r.label)).toEqual(['Rect width #3', 'Rect width #4']);
  });

  it('snap_delta_lands_on_a_frame', () => {
    expect(snapDelta(0.5, 0.123)).toBeCloseTo(0.116667, 6);
    expect(snapDelta(0, -0.001) === 0).toBe(true);
  });

  it('keys_at', () => {
    expect(keysAt(BOUNCE, [2], 'y', 1.00005)).toEqual([10]);
    expect(keysAt(BOUNCE, [2], 'y', 0.5)).toEqual([]);
  });

  it('keys_in_a_marquee_clamp_past_keys_to_the_end', () => {
    const r = rows(BOUNCE, new Set());
    // Row 0 (y) centre at 12, row 1 (rotation) at 36; at 600 px/s, t 0 is x 8 and t 1 is x 608.
    expect(keysIn(r, 600, 1, { x0: 0, y0: 0, x1: 20, y1: 40 })).toEqual([9, 12]);
    expect(keysIn(r, 600, 1, { x0: 620, y0: 20, x1: 500, y1: 2 })).toEqual([10]); // any corner order
    expect(keysIn(r, 600, 0.5, { x0: 300, y0: 0, x1: 310, y1: 20 })).toEqual([10]); // t 1 past a 0.5 s end: at x 308
  });

  it('event_row', () => {
    const success: AnimationInfo = {
      id: 19,
      name: 'Success',
      duration: 0.5,
      loop: 'oneShot',
      speed: 1,
      properties: [],
      events: [{ id: 56, eventId: 15, time: 0.4 }],
    };
    const events = [
      { id: 14, name: 'press', payload: '' },
      { id: 15, name: 'success', payload: 'done' },
    ];
    expect(eventRow(success, events)).toEqual({
      id: -1,
      label: 'Events',
      kind: 'event',
      keys: [{ id: 56, time: 0.4 }],
    });
    expect(eventRow(success, [])).toBeNull();
  });
});
