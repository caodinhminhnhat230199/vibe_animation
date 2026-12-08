import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { debugDump, decode, formatNum } from '../src/render/decode';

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

  it('formatNum_matches_shared_vectors', () => {
    const lines = readFileSync(new URL('../../../fixtures/debug-num-vectors.txt', import.meta.url), 'utf8')
      .split('\n')
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith('#'));
    for (const line of lines) {
      const [hex, want] = line.split(' ');
      const v = new Float32Array(new Uint32Array([parseInt(hex, 16)]).buffer)[0];
      expect(formatNum(v), hex).toBe(want);
    }
  });
});
