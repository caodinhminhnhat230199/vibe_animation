import { describe, expect, it } from 'vitest';
import { computeSmartSpacing, snapBox, snapPoint } from '../src/tools/snap';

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

  it('snap_uses_epsilon_for_ties_and_threshold', () => {
    // 1.00001 vs 1.00000: within SNAP_EPS -> earlier target wins deterministically.
    const s = snapBox([10, 0, 2, 2], [[0, 0, 9.00001, 100], [0, 0, 13, 100]], 4);
    expect(s.dx).toBeCloseTo(-0.99999, 5);
    // Just beyond threshold by 0.5e-4 still snaps thanks to epsilon.
    const edge = snapBox([104.00005, 20, 10, 10], [[0, 0, 100, 100]], 4);
    expect(edge.guides).toHaveLength(1);
    expect(edge.guides[0].at).toBe(100);
  });

  it('snap_point_respects_locked_axis_for_edge_resize', () => {
    const s = snapPoint([98.5, 42.3], [[0, 0, 100, 100]], 4, 'y');
    expect(s.p[0]).toBeCloseTo(100, 9);
    expect(s.p[1]).toBeCloseTo(42.3, 9); // locked axis untouched, not rounded
    expect(s.guides).toEqual([{ axis: 'x', at: 100, from: 0, to: 100 }]);
  });

  it('smart_spacing_computes_gaps_and_insets', () => {
    // Disjoint sibling to the right: gap = 200 - 150 = 50.
    const gap = computeSmartSpacing([100, 50, 50, 40], [200, 60, 80, 40]);
    expect(gap).toEqual([{ axis: 'x', from: 150, to: 200, at: 75, distance: 50 }]);
    // Selected inside artboard: 4 inset lines.
    const inset = computeSmartSpacing([40, 20, 100, 60], [0, 0, 400, 300]);
    expect(inset.map((l) => [l.axis, l.distance])).toEqual([
      ['x', 40],
      ['x', 260],
      ['y', 20],
      ['y', 220],
    ]);
  });
});
