import { describe, expect, it } from 'vitest';
import type { Matrix, Pt2 } from '../src/core/types';
import { invert, mapPoint, pickHandle, resizeMatrix, rotateMatrix, type Box } from '../src/tools/handles';

const B0: Box = [[50, 15], [150, 15], [150, 65], [50, 65]];

const near = (m: Matrix, want: number[]) => {
  expect(m).toHaveLength(6);
  m.forEach((v, i) => expect(Math.abs(v - want[i]), `entry ${i}: ${m} vs ${want}`).toBeLessThan(1e-9));
};

describe('handles', () => {
  it('resize_corner_and_edge', () => {
    near(resizeMatrix(B0, 'se', [150, 65], [250, 115], {}), [2, 0, 0, 2, -50, -15]);
    near(resizeMatrix(B0, 'e', [150, 40], [200, 40], {}), [1.5, 0, 0, 1, -25, 0]);
  });

  it('resize_proportional_and_from_center', () => {
    near(resizeMatrix(B0, 'e', [150, 40], [200, 40], { proportional: true }), [1.5, 0, 0, 1.5, -25, -20]);
    near(resizeMatrix(B0, 'se', [150, 65], [250, 65], { proportional: true }), [2, 0, 0, 2, -50, -15]);
    near(resizeMatrix(B0, 'se', [150, 65], [250, 115], { fromCenter: true }), [3, 0, 0, 3, -200, -80]);
  });

  it('resize_past_the_anchor_flips', () => {
    near(resizeMatrix(B0, 'e', [150, 40], [0, 40], {}), [-0.5, 0, 0, 1, 75, 0]);
    near(resizeMatrix(B0, 'e', [150, 40], [50, 40], {}), [0, 0, 0, 1, 50, 0]);
  });

  it('resize_in_a_rotated_box', () => {
    const box: Box = [[0, 0], [0, 100], [-50, 100], [-50, 0]];
    near(resizeMatrix(box, 'e', [-25, 100], [-25, 200], {}), [1, 0, 0, 2, 0, 0]);
  });

  it('resize_of_a_degenerate_box_stays_finite', () => {
    const line: Box = [[0, 0], [0, 0], [0, 50], [0, 50]];
    near(resizeMatrix(line, 's', [0, 50], [0, 100], {}), [1, 0, 0, 2, 0, 0]);
    expect(resizeMatrix(line, 'e', [0, 25], [40, 25], {}).every(Number.isFinite)).toBe(true);
  });

  it('rotate_and_snap', () => {
    near(rotateMatrix(B0, [150, 40], [100, 90], false), [0, 1, -1, 0, 140, -60]);
    const deg20 = (20 * Math.PI) / 180;
    const to: Pt2 = [100 + 50 * Math.cos(deg20), 40 + 50 * Math.sin(deg20)];
    const m = rotateMatrix(B0, [150, 40], to, true);
    expect(m[0]).toBeCloseTo(0.965926, 6);
    expect(m[1]).toBeCloseTo(0.258819, 6);
  });

  it('pick_handles', () => {
    expect(pickHandle(B0, [50, 15], 1)).toEqual({ kind: 'resize', handle: 'nw' });
    expect(pickHandle(B0, [40, 5], 1)).toEqual({ kind: 'rotate', handle: 'nw' });
    expect(pickHandle(B0, [150, 40], 1)).toEqual({ kind: 'resize', handle: 'e' });
    expect(pickHandle(B0, [100, 40], 1)).toBeNull();
    expect(pickHandle(B0, [46, 15], 2)).toEqual({ kind: 'rotate', handle: 'nw' });
    expect(pickHandle(B0, [40, 15], 2)).toBeNull();
  });

  it('invert_and_map', () => {
    near(invert([2, 0, 0, 4, 10, 20]) as Matrix, [0.5, 0, 0, 0.25, -5, -5]);
    expect(invert([0, 0, 0, 1, 0, 0])).toBeNull();
    expect(mapPoint([0, 1, -1, 0, 5, 0], [1, 2])).toEqual([3, 1]);
  });
});
