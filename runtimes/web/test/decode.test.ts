import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { debugDump, decode } from '../src/render/decode';

const golden = new URL('../../../fixtures/golden/bounce/', import.meta.url);

describe('decode', () => {
  it.each(['t0000', 't0250', 't0500', 't1000'])('golden_matches_rust %s', (name) => {
    const bin = readFileSync(new URL(`${name}.bin`, golden));
    const txt = readFileSync(new URL(`${name}.txt`, golden), 'utf8');
    expect(debugDump(decode(new Uint8Array(bin)))).toBe(txt);
  });

  it('unknown_opcode_throws', () => {
    expect(() => decode(new Uint8Array([0x7f]))).toThrow('opcode 0x7f at 0');
  });
});
