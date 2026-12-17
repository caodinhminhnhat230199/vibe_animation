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

  it('golden case list has 136 entries', () => expect(cases).toHaveLength(136));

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

  it('decode_error_carries_the_commands_before_it', () => {
    let err: unknown;
    try {
      decode(hexBytes('0203' + '7f' + '02'));
    } catch (e) {
      err = e;
    }
    expect((err as DecodeError).message).toBe('unknown opcode 0x7f at offset 2');
    expect((err as DecodeError).commands).toEqual([{ op: 'save' }, { op: 'restore' }]);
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

  it('decode_copies_out_of_the_input', () => {
    const { bin, txt } = read('contract', 'drawlist');
    const copy = bin.slice();
    const cmds = decode(copy);
    copy.fill(0);
    expect(debugDump(cmds)).toBe(txt);
  });

  it('decodes_and_dumps_v1_1_mask_opcodes_matching_rust', () => {
    const bytes = hexBytes('10001112' + '10011112' + '10021112' + '10031112');
    expect(debugDump(decode(bytes))).toBe(
      [
        'MASK_BEGIN alpha',
        'MASK_CONTENT',
        'MASK_END',
        'MASK_BEGIN luminance',
        'MASK_CONTENT',
        'MASK_END',
        'MASK_BEGIN alpha-inverted',
        'MASK_CONTENT',
        'MASK_END',
        'MASK_BEGIN luminance-inverted',
        'MASK_CONTENT',
        'MASK_END',
        '',
      ].join('\n'),
    );
    expect(() => decode(hexBytes('1004'))).toThrowError(
      new DecodeError('unknown mask 4 at offset 1'),
    );
    expect(() => decode(hexBytes('10'))).toThrowError(
      new DecodeError('buffer truncated at offset 1'),
    );
  });
});
