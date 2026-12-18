export type Matrix = [number, number, number, number, number, number];
export interface Stop {
  position: number;
  argb: number;
}
export type Paint =
  | { kind: 'solid'; argb: number }
  | { kind: 'linear'; x0: number; y0: number; x1: number; y1: number; stops: Stop[] }
  | { kind: 'radial'; cx: number; cy: number; radius: number; stops: Stop[] };

export interface EffectStackItem {
  kind: 1 | 2 | 3 | 4 | 5;
  sigma: number;
  offsetX: number;
  offsetY: number;
  spread: number;
  color: number;
}

export type Command =
  | { op: 'definePath' | 'updatePath'; id: number; verbs: Uint8Array; points: Float32Array }
  | { op: 'freePath'; id: number }
  | { op: 'save' }
  | { op: 'restore' }
  | { op: 'layerEnd' }
  | { op: 'transform'; m: Matrix }
  | { op: 'clipPath'; pathId: number; rule: 0 | 1; m: Matrix }
  | { op: 'fill'; pathId: number; rule: 0 | 1; paint: Paint }
  | {
      op: 'stroke';
      pathId: number;
      thickness: number;
      cap: 0 | 1 | 2;
      join: 0 | 1 | 2;
      miterLimit: number;
      paint: Paint;
    }
  | { op: 'layerBegin'; opacity: number; blend: number }
  | { op: 'effectBegin'; opacity: number; blend: number; effect: 1 | 2; sigma: number; tint: number }
  | { op: 'effectStackBegin'; opacity: number; blend: number; effects: EffectStackItem[] }
  | { op: 'defineImage'; id: number; mime: 0 | 1; bytes: Uint8Array }
  | { op: 'image'; id: number; x: number; y: number; width: number; height: number; opacity: number }
  | { op: 'maskBegin'; mode: MaskMode }
  | { op: 'maskContent' }
  | { op: 'maskEnd' }
  | {
      op: 'vertices';
      imageId: number;
      vertices: Float32Array;
      indices: Uint16Array;
      paint: Paint;
    };

export const MAX_MESH_VERTICES = 4096;
export const MAX_MESH_TRIANGLES = 8192;

export type MaskMode = 0 | 1 | 2 | 3; // 0 alpha, 1 luminance, 2 alpha-inverted, 3 luminance-inverted

/** Message is the Rust `DecodeError` Display text; `commands` are the ones decoded before the error. */
export class DecodeError extends Error {
  commands: Command[] = [];
}

const VERB_POINTS = [1, 1, 3, 0]; // MOVE, LINE, CUBIC, CLOSE
const VERB_NAMES = ['M', 'L', 'C', 'Z'];
const BLEND_NAMES = [
  'normal',
  'multiply',
  'screen',
  'overlay',
  'darken',
  'lighten',
  'color-dodge',
  'color-burn',
  'hard-light',
  'soft-light',
  'difference',
  'exclusion',
];
const CAP_NAMES = ['butt', 'round', 'square'];
const JOIN_NAMES = ['miter', 'round', 'bevel'];
const MIME_NAMES = ['png', 'jpeg'];
const MASK_NAMES = ['alpha', 'luminance', 'alpha-inverted', 'luminance-inverted'];

/** Decodes a draw list v1 (little-endian, no padding), copying out of `bytes`. Throws `DecodeError`. */
export function decode(bytes: Uint8Array): Command[] {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const cmds: Command[] = [];
  let p = 0;
  const fail = (message: string) => Object.assign(new DecodeError(message), { commands: cmds });
  // Every read goes through here, in Rust's read order, so offsets match.
  const take = (n: number): number => {
    if (n > bytes.length - p) throw fail(`buffer truncated at offset ${p}`);
    const at = p;
    p += n;
    return at;
  };
  const u8 = () => bytes[take(1)];
  const u16 = () => view.getUint16(take(2), true);
  const u32 = () => view.getUint32(take(4), true);
  const f32 = () => view.getFloat32(take(4), true);
  const enumU8 = (field: string, count: number) => {
    const at = p;
    const v = u8();
    if (v >= count) throw fail(`unknown ${field} ${v} at offset ${at}`);
    return v;
  };
  const rule = () => {
    const at = p;
    const v = u8();
    if (v > 1) throw fail(`unknown fill rule ${v} at offset ${at}`);
    return v as 0 | 1;
  };
  const matrix = (): Matrix => [f32(), f32(), f32(), f32(), f32(), f32()];
  const stops = (): Stop[] => {
    const n = u32();
    const at = take(n * 8);
    return Array.from({ length: n }, (_, i) => ({
      position: view.getFloat32(at + i * 8, true),
      argb: view.getUint32(at + i * 8 + 4, true),
    }));
  };
  const readPaint = (): Paint => {
    const at = p;
    const kind = u8();
    if (kind === 0) return { kind: 'solid', argb: u32() };
    if (kind === 1) {
      const [x0, y0, x1, y1] = [f32(), f32(), f32(), f32()];
      return { kind: 'linear', x0, y0, x1, y1, stops: stops() };
    }
    if (kind === 2) {
      const [cx, cy, radius] = [f32(), f32(), f32()];
      return { kind: 'radial', cx, cy, radius, stops: stops() };
    }
    throw fail(`unknown paint ${kind} at offset ${at}`);
  };
  const pathBody = (op: 'definePath' | 'updatePath'): Command => {
    const id = u32();
    const verbCount = u32();
    const at = take(verbCount);
    const verbs = bytes.slice(at, at + verbCount);
    verbs.forEach((v, i) => {
      if (v > 3) throw fail(`unknown path verb ${v} at offset ${at + i}`);
    });
    const pointCount = u32();
    const pat = take(pointCount * 8);
    const points = new Float32Array(pointCount * 2);
    for (let i = 0; i < points.length; i++) points[i] = view.getFloat32(pat + i * 4, true);
    return { op, id, verbs, points };
  };
  while (p < bytes.length) {
    const start = p;
    const opcode = u8();
    switch (opcode) {
      case 0x01:
        cmds.push(pathBody('definePath'));
        break;
      case 0x02:
        cmds.push({ op: 'save' });
        break;
      case 0x03:
        cmds.push({ op: 'restore' });
        break;
      case 0x04:
        cmds.push({ op: 'transform', m: matrix() });
        break;
      case 0x05: {
        const pathId = u32();
        const argb = u32();
        cmds.push({ op: 'fill', pathId, rule: rule(), paint: { kind: 'solid', argb } });
        break;
      }
      case 0x06:
        cmds.push(pathBody('updatePath'));
        break;
      case 0x07:
        cmds.push({ op: 'freePath', id: u32() });
        break;
      case 0x08: {
        const pathId = u32();
        const r = rule();
        cmds.push({ op: 'clipPath', pathId, rule: r, m: matrix() });
        break;
      }
      case 0x09: {
        const pathId = u32();
        const r = rule();
        const [x0, y0, x1, y1] = [f32(), f32(), f32(), f32()];
        cmds.push({ op: 'fill', pathId, rule: r, paint: { kind: 'linear', x0, y0, x1, y1, stops: stops() } });
        break;
      }
      case 0x0a: {
        const pathId = u32();
        const r = rule();
        const [cx, cy, radius] = [f32(), f32(), f32()];
        cmds.push({ op: 'fill', pathId, rule: r, paint: { kind: 'radial', cx, cy, radius, stops: stops() } });
        break;
      }
      case 0x0b: {
        const pathId = u32();
        const thickness = f32();
        const cap = enumU8('cap', 3) as 0 | 1 | 2;
        const join = enumU8('join', 3) as 0 | 1 | 2;
        const miterLimit = f32();
        cmds.push({ op: 'stroke', pathId, thickness, cap, join, miterLimit, paint: readPaint() });
        break;
      }
      case 0x0c: {
        const opacity = f32();
        cmds.push({ op: 'layerBegin', opacity, blend: enumU8('blend', 12) });
        break;
      }
      case 0x0d:
        cmds.push({ op: 'layerEnd' });
        break;
      case 0x0e: {
        const id = u32();
        const mime = enumU8('mime', 2) as 0 | 1;
        const len = u32();
        const at = take(len);
        cmds.push({ op: 'defineImage', id, mime, bytes: bytes.slice(at, at + len) });
        break;
      }
      case 0x0f: {
        const id = u32();
        const [x, y, width, height, opacity] = [f32(), f32(), f32(), f32(), f32()];
        cmds.push({ op: 'image', id, x, y, width, height, opacity });
        break;
      }
      case 0x10:
        cmds.push({ op: 'maskBegin', mode: enumU8('mask', 4) as MaskMode });
        break;
      case 0x11:
        cmds.push({ op: 'maskContent' });
        break;
      case 0x12:
        cmds.push({ op: 'maskEnd' });
        break;
      case 0x13: {
        const opacity = f32();
        const blend = enumU8('blend', 12);
        const at = p;
        const effect = u8();
        if (effect !== 1 && effect !== 2) throw fail(`unknown effect ${effect} at offset ${at}`);
        cmds.push({ op: 'effectBegin', opacity, blend, effect, sigma: f32(), tint: u32() });
        break;
      }
      case 0x14: {
        const imageId = u32();
        const nvAt = p;
        const nv = u16();
        if (nv > MAX_MESH_VERTICES) throw fail(`unknown mesh_vertex_count 0 at offset ${nvAt}`);
        const vAt = take(nv * 16);
        const vertices = new Float32Array(nv * 4);
        for (let i = 0; i < vertices.length; i++) vertices[i] = view.getFloat32(vAt + i * 4, true);
        const niAt = p;
        const ni = u32();
        if (ni % 3 !== 0 || ni > MAX_MESH_TRIANGLES * 3) {
          throw fail(`unknown mesh_index_count ${ni & 0xff} at offset ${niAt}`);
        }
        const iAt = take(ni * 2);
        const indices = new Uint16Array(ni);
        for (let k = 0; k < ni; k++) {
          const idx = view.getUint16(iAt + k * 2, true);
          if (idx >= nv) throw fail(`unknown mesh_index ${idx & 0xff} at offset ${iAt + k * 2}`);
          indices[k] = idx;
        }
        cmds.push({ op: 'vertices', imageId, vertices, indices, paint: readPaint() });
        break;
      }
      case 0x15: {
        const opacity = f32();
        const blend = enumU8('blend', 12);
        const countAt = p;
        const count = u8();
        if (count === 0 || count > 8) throw fail(`unknown effect_count ${count} at offset ${countAt}`);
        const effects: EffectStackItem[] = [];
        for (let i = 0; i < count; i++) {
          const kindAt = p;
          const kind = u8();
          if (kind < 1 || kind > 5) throw fail(`unknown effect_kind ${kind} at offset ${kindAt}`);
          effects.push({
            kind: kind as 1 | 2 | 3 | 4 | 5,
            sigma: f32(),
            offsetX: f32(),
            offsetY: f32(),
            spread: f32(),
            color: u32(),
          });
        }
        cmds.push({ op: 'effectStackBegin', opacity, blend, effects });
        break;
      }
      default:
        throw fail(`unknown opcode 0x${opcode.toString(16).padStart(2, '0')} at offset ${start}`);
    }
  }
  return cmds;
}

const MAX_EXACT = 2 ** 53 - 1;

/** Debug-text number: shared rule with Rust and Dart (round half away from zero, clamp to ±(2^53−1), NaN → 0). */
export function formatNum(v: number): string {
  const x = v * 1000;
  const r = Math.sign(x) * Math.round(Math.abs(x)); // Math.round alone rounds -0.5 toward +inf
  const n = Number.isNaN(r) ? 0 : Math.min(Math.max(r, -MAX_EXACT), MAX_EXACT);
  if (n === 0) return '0.000';
  const a = Math.abs(n);
  return `${n < 0 ? '-' : ''}${(a - (a % 1000)) / 1000}.${String(a % 1000).padStart(3, '0')}`;
}

const hex8 = (argb: number) => `0x${argb.toString(16).padStart(8, '0')}`;
const nums = (...v: number[]) => v.map(formatNum).join(' ');
const rule = (r: number) => (r === 1 ? 'evenodd' : 'nonzero');
const stopsText = (stops: Stop[]) => stops.map((s) => ` ${formatNum(s.position)} ${hex8(s.argb)}`).join('');

function paintText(p: Paint): string {
  switch (p.kind) {
    case 'solid':
      return `solid ${hex8(p.argb)}`;
    case 'linear':
      return `linear ${nums(p.x0, p.y0, p.x1, p.y1)}${stopsText(p.stops)}`;
    case 'radial':
      return `radial ${nums(p.cx, p.cy, p.radius)}${stopsText(p.stops)}`;
  }
}

function pathText(verbs: Uint8Array, points: Float32Array): string {
  let out = '';
  let pi = 0;
  for (const verb of verbs) {
    out += ` ${VERB_NAMES[verb]}`;
    // Like Rust's take(n): print only the coordinates that exist.
    const end = Math.min(pi + VERB_POINTS[verb] * 2, points.length);
    for (; pi < end; pi += 2) out += ` ${nums(points[pi], points[pi + 1])}`;
    pi = end;
  }
  return out;
}

/** Text form shared with the Rust and Dart golden tests. */
export function debugDump(cmds: Command[]): string {
  let out = '';
  for (const c of cmds) {
    switch (c.op) {
      case 'definePath':
        out += `DEFINE_PATH ${c.id}${pathText(c.verbs, c.points)}`;
        break;
      case 'updatePath':
        out += `UPDATE_PATH ${c.id}${pathText(c.verbs, c.points)}`;
        break;
      case 'freePath':
        out += `FREE_PATH ${c.id}`;
        break;
      case 'save':
        out += 'SAVE';
        break;
      case 'restore':
        out += 'RESTORE';
        break;
      case 'layerEnd':
        out += 'LAYER_END';
        break;
      case 'transform':
        out += `TRANSFORM ${nums(...c.m)}`;
        break;
      case 'clipPath':
        out += `CLIP_PATH ${c.pathId} ${rule(c.rule)} ${nums(...c.m)}`;
        break;
      case 'fill': {
        const p = c.paint;
        if (p.kind === 'solid') out += `FILL_SOLID ${c.pathId} ${hex8(p.argb)} ${rule(c.rule)}`;
        else out += `FILL_${p.kind === 'linear' ? 'LINEAR' : 'RADIAL'} ${c.pathId} ${rule(c.rule)} ${paintText(p).slice(p.kind.length + 1)}`;
        break;
      }
      case 'stroke':
        out += `STROKE ${c.pathId} ${formatNum(c.thickness)} ${CAP_NAMES[c.cap]} ${JOIN_NAMES[c.join]} ${formatNum(c.miterLimit)} ${paintText(c.paint)}`;
        break;
      case 'layerBegin':
        out += `LAYER_BEGIN ${formatNum(c.opacity)} ${BLEND_NAMES[c.blend]}`;
        break;
      case 'effectBegin':
        out += `EFFECT_BEGIN ${formatNum(c.opacity)} ${BLEND_NAMES[c.blend]} ${c.effect === 1 ? 'blur' : 'glow'} ${formatNum(c.sigma)} #${c.tint.toString(16).padStart(8, '0').toUpperCase()}`;
        break;
      case 'effectStackBegin': {
        const kindName = (k: number) =>
          k === 1 ? 'layerBlur' : k === 2 ? 'outerGlow' : k === 3 ? 'dropShadow' : k === 4 ? 'innerShadow' : 'backgroundBlur';
        out += `EFFECT_STACK_BEGIN ${formatNum(c.opacity)} ${BLEND_NAMES[c.blend]} ${c.effects.length}`;
        for (const e of c.effects) {
          out += ` (${kindName(e.kind)} ${formatNum(e.sigma)} ${formatNum(e.offsetX)} ${formatNum(e.offsetY)} ${formatNum(e.spread)} #${e.color.toString(16).padStart(8, '0').toUpperCase()})`;
        }
        break;
      }
      case 'defineImage':
        out += `DEFINE_IMAGE ${c.id} ${MIME_NAMES[c.mime]} ${c.bytes.length}`;
        break;
      case 'image':
        out += `IMAGE ${c.id} ${nums(c.x, c.y, c.width, c.height, c.opacity)}`;
        break;
      case 'maskBegin':
        out += `MASK_BEGIN ${MASK_NAMES[c.mode]}`;
        break;
      case 'maskContent':
        out += 'MASK_CONTENT';
        break;
      case 'maskEnd':
        out += 'MASK_END';
        break;
      case 'vertices': {
        const nv = c.vertices.length / 4;
        out += `VERTICES ${c.imageId} ${nv}`;
        for (let k = 0; k < c.vertices.length; k++) out += ` ${formatNum(c.vertices[k])}`;
        out += ` ${c.indices.length}`;
        for (let k = 0; k < c.indices.length; k++) out += ` ${c.indices[k]}`;
        out += ` ${paintText(c.paint)}`;
        break;
      }
    }
    out += '\n';
  }
  return out;
}
