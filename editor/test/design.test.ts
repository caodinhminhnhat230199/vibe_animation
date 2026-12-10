import { describe, expect, it } from 'vitest';
import type { Bounds } from '../src/core/types';
import { designFields, fmt, positionMatrix, rotationMatrix } from '../src/panels/design';
import { rotateAbout } from '../src/tools/handles';

const B0: Bounds = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };

describe('designFields', () => {
  it('reads_bounce_bounds', () => {
    expect(designFields(B0)).toEqual({ x: 50, y: 15, w: 100, h: 50, rotation: 0 });
  });

  it('uses_figma_rotation_sign', () => {
    const b: Bounds = { aabb: [0, 0, 0, 0], obb: { corners: [[10.004, 20], [10, 50], [-20, 50], [-20, 20]], width: 30.125, height: 30, rotation: Math.PI / 2 } };
    expect(designFields(b)).toEqual({ x: 10.004, y: 20, w: 30.125, h: 30, rotation: -90 });
  });

  it('null_is_null', () => {
    expect(designFields(null)).toBeNull();
  });
});

describe('fmt', () => {
  it('rounds_to_two_decimals', () => {
    expect([fmt(10.004), fmt(30.125), fmt(100)]).toEqual(['10', '30.13', '100']);
  });

  it('negative_zero_is_zero', () => {
    expect([fmt(-0.001), fmt(-0)]).toEqual(['0', '0']);
  });
});

describe('field matrices', () => {
  it('position_translates_to_corner_0', () => {
    expect(positionMatrix(B0, 'x', 60)).toEqual([1, 0, 0, 1, 10, 0]);
    expect(positionMatrix(B0, 'y', 5)).toEqual([1, 0, 0, 1, 0, -10]);
  });

  it('rotation_turns_about_the_center_to_figma_degrees', () => {
    const m = rotationMatrix(B0, 90);
    [0, -1, 1, 0, 60, 140].forEach((v, i) => expect(m[i]).toBeCloseTo(v, 9));
  });

  it('rotate_about_origin', () => {
    const m = rotateAbout([0, 0], Math.PI / 2);
    [0, 1, -1, 0, 0, 0].forEach((v, i) => expect(m[i]).toBeCloseTo(v, 9));
  });
});
