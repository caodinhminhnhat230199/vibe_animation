import { describe, expect, it } from 'vitest';
import type { AnimationInfo } from '../src/core/types';
import { keyState, toggleKey } from '../src/panels/keys';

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
  events: [],
};
const at = (time: number) => ({ animation: BOUNCE, time });

describe('keys', () => {
  it('key_state', () => {
    expect(keyState(at(0), [2], 'y')).toBe('key');
    expect(keyState(at(0.00005), [2], 'y')).toBe('key'); // within 1e-4 s: the same time
    expect(keyState(at(0.5), [2], 'y')).toBe('animated');
    expect(keyState(at(0), [2], 'x')).toBe('none');
    expect(keyState(at(0), [2, 3], 'y')).toBe('animated'); // 3 has no key
    expect(keyState(at(0), [], 'y')).toBe('none');
  });

  it('toggle_key', () => {
    expect(toggleKey(at(0), [2], 'y', () => 1)).toEqual([{ op: 'deleteKeyframe', ids: [9] }]);
    expect(toggleKey(at(0.5), [2], 'x', () => 100)).toEqual([
      { op: 'setKeyframe', animationId: 6, id: 2, key: 'x', time: 0.5, value: 100 },
    ]);
    expect(toggleKey(at(0.5), [2, 4], 'y', (id) => id * 10)).toEqual([
      { op: 'setKeyframe', animationId: 6, id: 2, key: 'y', time: 0.5, value: 20 },
      { op: 'setKeyframe', animationId: 6, id: 4, key: 'y', time: 0.5, value: 40 },
    ]);
    // A target without a value (no such property) is skipped.
    expect(toggleKey(at(0.5), [2, 4], 'x', (id) => (id === 2 ? null : 7))).toEqual([
      { op: 'setKeyframe', animationId: 6, id: 4, key: 'x', time: 0.5, value: 7 },
    ]);
  });
});
