import { describe, expect, it } from 'vitest';
import type { Bounds } from '../src/core/types';
import { designFields } from '../src/panels/design';

describe('designFields', () => {
  it('reads_bounce_bounds', () => {
    const b: Bounds = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };
    expect(designFields(b)).toEqual({ x: '50', y: '15', w: '100', h: '50', rotation: '0' });
  });

  it('rounds_and_uses_figma_rotation_sign', () => {
    const b: Bounds = { aabb: [0, 0, 0, 0], obb: { corners: [[10.004, 20], [10, 50], [-20, 50], [-20, 20]], width: 30.125, height: 30, rotation: Math.PI / 2 } };
    expect(designFields(b)).toEqual({ x: '10', y: '20', w: '30.13', h: '30', rotation: '-90' });
  });

  it('negative_zero_is_zero', () => {
    const b: Bounds = { aabb: [0, 0, 0, 0], obb: { corners: [[-0.001, 0], [0, 0], [0, 0], [0, 0]], width: 0, height: 0, rotation: -0 } };
    expect(designFields(b)).toMatchObject({ x: '0', rotation: '0' });
  });

  it('null_is_empty', () => {
    expect(designFields(null)).toEqual({ x: '', y: '', w: '', h: '', rotation: '' });
  });
});
