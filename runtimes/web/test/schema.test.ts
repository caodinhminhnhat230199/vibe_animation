import { describe, expect, it } from 'vitest';
import { BlendMode, FillRule, LoopMode, PropertyKey, TypeKey } from '../src/generated/schema';

describe('schema', () => {
  it('generated_keys', () => {
    expect(TypeKey.Artboard).toBe(1);
    expect(PropertyKey.scaleX).toBe(7);
    expect(LoopMode.pingPong).toBe(2);
    expect(FillRule.evenodd).toBe(1);
  });
  it('p1b_keys', () => {
    expect(PropertyKey.blendMode).toBe(214);
    expect(BlendMode.exclusion).toBe(11);
    expect(TypeKey.Group).toBe(2);
  });
});
