import { describe, expect, it } from 'vitest';
import { snapBox, snapPoint } from '../src/tools/snap';

describe('snap', () => {
  it('snaps_edges_to_object_edges', () => {
    const s = snapBox([147.3, 20.2, 30, 30], [[0, 0, 400, 400], [100, 100, 50, 50]], 4);
    expect(s.dx).toBeCloseTo(2.7, 9);
    expect(s.dy).toBeCloseTo(-0.2, 9);
    expect(s.guides).toEqual([{ axis: 'x', at: 150, from: 20, to: 150 }]);
  });

  it('pixel_grid_without_targets', () => {
    const s = snapBox([10.4, 10.6, 5, 5], [], 4);
    expect(s.dx).toBeCloseTo(-0.4, 9);
    expect(s.dy).toBeCloseTo(0.4, 9);
    expect(s.guides).toEqual([]);
  });

  it('centers_snap', () => {
    const s = snapBox([180, 50, 41, 10], [[0, 0, 400, 400]], 4);
    expect(s.dx).toBeCloseTo(-0.5, 9);
    expect(s.guides).toEqual([{ axis: 'x', at: 200, from: 0, to: 400 }]);
  });

  it('nearest_wins_and_ties_take_the_earlier_target', () => {
    expect(snapBox([97, 0, 1, 1], [[0, 0, 100, 100], [0, 0, 99, 100]], 4).dx).toBeCloseTo(1, 9);
    expect(snapBox([10, 0, 2, 2], [[0, 0, 9, 100], [0, 0, 13, 100]], 4).dx).toBeCloseTo(-1, 9);
  });

  it('a_locked_axis_neither_moves_nor_guides', () => {
    const targets: [number, number, number, number][] = [[0, 0, 400, 400], [100, 100, 50, 50]];
    const free = snapBox([147.3, 98, 30, 30], targets, 4);
    expect(free.guides.map((g) => g.axis)).toEqual(['x', 'y']);
    const locked = snapBox([147.3, 98, 30, 30], targets, 4, 'x');
    expect(locked.dx).toBe(0);
    expect(locked.dy).toBeCloseTo(2, 9);
    // The y guide spans the box where it stays (x 147.3–177.3), not where an x snap would have put it.
    expect(locked.guides).toEqual([{ axis: 'y', at: 100, from: 100, to: 177.3 }]);
  });

  it('snap_point', () => {
    const s = snapPoint([99, 203.5], [[0, 0, 400, 400]], 4);
    expect(s.p[0]).toBeCloseTo(99, 9);
    expect(s.p[1]).toBeCloseTo(200, 9);
    expect(s.guides).toEqual([{ axis: 'y', at: 200, from: 0, to: 400 }]);
  });
});
