import { describe, expect, it } from 'vitest';
import { FillRule, LoopMode, PropertyKey, TypeKey } from '../src/generated/schema';

describe('schema', () => {
  it('generated_keys', () => {
    expect(TypeKey.Artboard).toBe(1);
    expect(PropertyKey.scaleX).toBe(7);
    expect(LoopMode.pingPong).toBe(2);
    expect(FillRule.evenodd).toBe(1);
  });
});
