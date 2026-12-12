import { describe, expect, it } from 'vitest';
import type { AnimationInfo } from '../src/core/types';
import { curvePath, dragHandle, PRESETS, segmentStarts } from '../src/panels/graph';

const linear = { type: 'linear' } as const;
// bounce.vbie.json's animation.
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [
    { id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: linear }, { id: 10, time: 1, value: 160, interpolation: linear }] },
    { id: 11, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'rotation', keyframes: [
      { id: 12, time: 0, value: 0, interpolation: linear }, { id: 13, time: 1, value: 3.14, interpolation: linear }] },
  ],
};

describe('graph', () => {
  it('presets', () => {
    expect(PRESETS.map((p) => p.label)).toEqual(['Linear', 'Ease', 'Ease in', 'Ease out', 'Ease in-out']);
    expect(PRESETS.map((p) => p.interpolation)).toEqual([
      { type: 'linear' },
      { type: 'cubic', x1: 0.25, y1: 0.1, x2: 0.25, y2: 1 },
      { type: 'cubic', x1: 0.42, y1: 0, x2: 1, y2: 1 },
      { type: 'cubic', x1: 0, y1: 0, x2: 0.58, y2: 1 },
      { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 },
    ]);
  });

  it('segment_starts', () => {
    expect(segmentStarts(BOUNCE, [9, 10, 12]).map((k) => k.id)).toEqual([9, 12]); // 10 is last in its property
    expect(segmentStarts(BOUNCE, [10, 13])).toEqual([]);
  });

  it('drag_handle_clamps', () => {
    const c = { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } as const;
    // x within [0, 1]; y unbounded (controller ruling for T11, amends the brief's [-1, 2]).
    expect(dragHandle(c, 1, [1.4, 3])).toEqual({ type: 'cubic', x1: 1, y1: 3, x2: 0.58, y2: 1 });
    expect(dragHandle(c, 2, [-0.2, -1.5])).toEqual({ type: 'cubic', x1: 0.42, y1: 0, x2: 0, y2: -1.5 });
  });

  it('curve_path', () => {
    expect(curvePath({ type: 'cubic', x1: 0.25, y1: 0, x2: 0.58, y2: 1 }, 160)).toBe('M0 160 C40 160 92.8 0 160 0');
  });
});
