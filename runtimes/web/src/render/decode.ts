export type Matrix = [number, number, number, number, number, number];

export type Command =
  | { op: 'definePath'; id: number; verbs: Uint8Array; points: Float32Array }
  | { op: 'save' }
  | { op: 'restore' }
  | { op: 'transform'; m: Matrix }
  | { op: 'fillSolid'; pathId: number; argb: number; rule: 0 | 1 };

const VERB_POINTS = [1, 1, 3, 0]; // MOVE, LINE, CUBIC, CLOSE

/** Decodes a P0 draw list (little-endian, no padding). Throws on malformed input. */
export function decode(bytes: Uint8Array): Command[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const cmds: Command[] = [];
  let p = 0;
  const need = (n: number, start: number) => {
    if (p + n > bytes.length) throw new Error(`truncated command at ${start}`);
  };
  while (p < bytes.length) {
    const start = p;
    const opcode = bytes[p++];
    switch (opcode) {
      case 0x01: {
        need(8, start);
        const id = view.getUint32(p, true);
        const verbCount = view.getUint32(p + 4, true);
        p += 8;
        need(verbCount + 4, start);
        const verbs = bytes.slice(p, p + verbCount);
        p += verbCount;
        const pointCount = view.getUint32(p, true);
        p += 4;
        need(pointCount * 8, start);
        const points = new Float32Array(pointCount * 2);
        for (let i = 0; i < points.length; i++, p += 4) points[i] = view.getFloat32(p, true);
        cmds.push({ op: 'definePath', id, verbs, points });
        break;
      }
      case 0x02:
        cmds.push({ op: 'save' });
        break;
      case 0x03:
        cmds.push({ op: 'restore' });
        break;
      case 0x04: {
        need(24, start);
        const m = [0, 1, 2, 3, 4, 5].map((i) => view.getFloat32(p + i * 4, true)) as Matrix;
        p += 24;
        cmds.push({ op: 'transform', m });
        break;
      }
      case 0x05: {
        need(9, start);
        const rule = bytes[p + 8] === 1 ? 1 : 0;
        cmds.push({
          op: 'fillSolid',
          pathId: view.getUint32(p, true),
          argb: view.getUint32(p + 4, true),
          rule,
        });
        p += 9;
        break;
      }
      default:
        throw new Error(`unknown opcode 0x${opcode.toString(16).padStart(2, '0')} at ${start}`);
    }
  }
  return cmds;
}

const num = (v: number) => (Math.abs(v) < 0.0005 ? 0 : v).toFixed(3);

/** Text form shared with the Rust and Dart golden tests. */
export function debugDump(cmds: Command[]): string {
  let out = '';
  for (const c of cmds) {
    switch (c.op) {
      case 'definePath': {
        const parts: string[] = [];
        let pi = 0;
        for (const verb of c.verbs) {
          const n = VERB_POINTS[verb] ?? 0;
          const coords: string[] = [];
          for (let k = 0; k < n * 2; k++) coords.push(num(c.points[pi * 2 + k]));
          pi += n;
          parts.push(['M', 'L', 'C', 'Z'][verb] ?? '?', ...coords);
        }
        out += `DEFINE_PATH ${c.id} ${parts.join(' ')}\n`;
        break;
      }
      case 'save':
        out += 'SAVE\n';
        break;
      case 'restore':
        out += 'RESTORE\n';
        break;
      case 'transform':
        out += `TRANSFORM ${c.m.map(num).join(' ')}\n`;
        break;
      case 'fillSolid':
        out += `FILL_SOLID ${c.pathId} 0x${c.argb.toString(16).padStart(8, '0')} ${c.rule === 1 ? 'evenodd' : 'nonzero'}\n`;
        break;
    }
  }
  return out;
}
