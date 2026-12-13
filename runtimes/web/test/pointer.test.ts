import { describe, expect, it } from 'vitest';
import { POINTER_KIND, pointerKinds } from '../src/api/pointer';

describe('pointerKinds', () => {
  it('pointer_kinds_map_dom_events', () => {
    expect(pointerKinds('pointerdown', 'mouse')).toEqual(['down']);
    expect(pointerKinds('pointermove', 'pen')).toEqual(['move']);
    expect(pointerKinds('pointerup', 'mouse')).toEqual(['up']);
    expect(pointerKinds('pointerup', 'touch')).toEqual(['up', 'leave']);
    expect(pointerKinds('pointerleave', 'mouse')).toEqual(['leave']);
    expect(pointerKinds('pointercancel', 'touch')).toEqual(['leave']);
    expect(pointerKinds('click', 'mouse')).toEqual([]);
  });

  it('pointer_kind_codes_match_the_core', () => {
    expect(POINTER_KIND).toEqual({ down: 0, up: 1, move: 2, leave: 3 });
  });
});
