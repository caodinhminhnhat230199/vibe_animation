import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { DecodeError, debugDump, decode, formatNum } from '../src/render/decode';

const fixtures = new URL('../../../fixtures/', import.meta.url);
const golden = new URL('golden/', fixtures);
const lines = (name: string) =>
  readFileSync(new URL(name, fixtures), 'utf8')
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('#'));
const hexBytes = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));
const read = (dir: string, name: string) => ({
  bin: new Uint8Array(readFileSync(new URL(`${dir}/${name}.bin`, golden))),
  txt: readFileSync(new URL(`${dir}/${name}.txt`, golden), 'utf8'),
});

const cases = readdirSync(golden, { withFileTypes: true })
  .filter((d) => d.isDirectory() && d.name !== 'contract')
  .flatMap((d) =>
    readdirSync(new URL(`${d.name}/`, golden))
      .filter((f) => f.endsWith('.bin'))
      .map((f) => `${d.name}/${f.slice(0, -4)}`),
  );

describe('decode', () => {
  it('contract_matches_rust', () => {
    const { bin, txt } = read('contract', 'drawlist');
    expect(debugDump(decode(bin))).toBe(txt);
  });

  it('golden case list has 80 entries', () => expect(cases).toHaveLength(80));

  it.each(cases)('goldens_match_rust %s', (c) => {
    const [dir, name] = c.split('/');
    const { bin, txt } = read(dir, name);
    expect(debugDump(decode(bin))).toBe(txt);
  });

  it('errors_match_rust', () => {
    for (const line of lines('decode-errors.txt')) {
      const i = line.indexOf(' ');
      const [hex, message] = [line.slice(0, i), line.slice(i + 1)];
      let err: unknown;
      try {
        decode(hexBytes(hex));
      } catch (e) {
        err = e;
      }
      expect(err, hex).toBeInstanceOf(DecodeError);
      expect((err as Error).message, hex).toBe(message);
    }
  });

  it('short_points_dump_like_rust', () => {
    const bytes = hexBytes('0101000000020000000002' + '02000000' + '0000803f' + '00000040' + '00004040' + '00008040');
    expect(debugDump(decode(bytes))).toBe('DEFINE_PATH 1 M 1.000 2.000 C 3.000 4.000\n');
  });

  it('formatNum_matches_shared_vectors', () => {
    for (const line of lines('debug-num-vectors.txt')) {
      const [hex, want] = line.split(' ');
      const v = new Float32Array(new Uint32Array([parseInt(hex, 16)]).buffer)[0];
      expect(formatNum(v), hex).toBe(want);
    }
  });

  it('formatNum_clamps_like_rust', () => {
    expect(formatNum(3.4028234663852886e38)).toBe('9007199254740.991');
    expect(formatNum(-Infinity)).toBe('-9007199254740.991');
    expect(formatNum(NaN)).toBe('0.000');
    expect(formatNum(9000000159744)).toBe('9000000159744.000');
  });

  it('decode_copies_out_of_the_input', () => {
    const { bin, txt } = read('contract', 'drawlist');
    const copy = bin.slice();
    const cmds = decode(copy);
    copy.fill(0);
    expect(debugDump(cmds)).toBe(txt);
  });
});
