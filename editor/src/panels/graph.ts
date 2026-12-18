import type { AnimationInfo, Command, Interpolation, KeyedInfo, KeyframeInfo } from '../core/types';
import { SAME_TIME } from './timeline-model';

export type Cubic = Extract<Interpolation, { type: 'cubic' }>;

const cubic = (x1: number, y1: number, x2: number, y2: number): Cubic => ({ type: 'cubic', x1, y1, x2, y2 });

/** The preset buttons (Call 11). */
export const PRESETS: { label: string; interpolation: Interpolation }[] = [
  { label: 'Linear', interpolation: { type: 'linear' } },
  { label: 'Ease', interpolation: cubic(0.25, 0.1, 0.25, 1) },
  { label: 'Ease in', interpolation: cubic(0.42, 0, 1, 1) },
  { label: 'Ease out', interpolation: cubic(0, 0, 0.58, 1) },
  { label: 'Ease in-out', interpolation: cubic(0.42, 0, 0.58, 1) },
];

/** Pro easing presets (T-24). */
export const PRO_PRESETS: { label: string; interpolation: Interpolation }[] = [
  { label: 'Ease Out Expo', interpolation: cubic(0.16, 1, 0.3, 1) },
  { label: 'Back Out', interpolation: cubic(0.34, 1.56, 0.64, 1) },
  { label: 'Spring Snappy', interpolation: { type: 'spring', mass: 1, stiffness: 300, damping: 24 } },
  { label: 'Spring Bouncy', interpolation: { type: 'spring', mass: 1, stiffness: 220, damping: 12 } },
];

/** The selected keys that start a segment (a later key exists in their property), in property order. */
export const segmentStarts = (anim: AnimationInfo, keys: number[]): KeyframeInfo[] =>
  anim.properties.flatMap((p) =>
    p.keyframes.filter((k) => keys.includes(k.id) && p.keyframes.some((o) => o.time > k.time + SAME_TIME)));

/** Handle `which` moved to curve point `p`: x within [0, 1] (the core rejects others), y free. A non-finite coordinate keeps its value. */
export function dragHandle(c: Cubic, which: 1 | 2, [x, y]: [number, number]): Cubic {
  const [ox, oy] = which === 1 ? [c.x1, c.y1] : [c.x2, c.y2];
  const cx = Number.isFinite(x) ? Math.min(1, Math.max(0, x)) : ox;
  const cy = Number.isFinite(y) ? y : oy;
  return which === 1 ? { ...c, x1: cx, y1: cy } : { ...c, x2: cx, y2: cy };
}

/** Elastic and spring parameters with the runtime defaults (the `animations` query fills them too). */
export const PARAMS = { amplitude: 1, period: 0.3, mass: 1, stiffness: 100, damping: 10 } as const;
export type Param = keyof typeof PARAMS;

/** Parameter `key` of `i`, its default when unset. */
export const param = (i: Interpolation, key: Param): number =>
  (i as Partial<Record<Param, number>>)[key] ?? PARAMS[key];

/** `get` of every segment start when all agree, else null (Mixed). */
export function common<T>(starts: KeyframeInfo[], get: (i: Interpolation) => T): T | null {
  const v = get(starts[0].interpolation);
  return starts.every((k) => get(k.interpolation) === v) ? v : null;
}

/**
 * `f` applied to each segment's own interpolation: one `setInterpolation` per distinct result, so an edit of one
 * parameter keeps every segment's other parameters.
 */
export function perSegment(starts: KeyframeInfo[], f: (i: Interpolation) => Interpolation): Command[] {
  const groups = new Map<string, { ids: number[]; interpolation: Interpolation }>();
  for (const k of starts) {
    const interpolation = f(k.interpolation);
    const key = JSON.stringify(interpolation);
    const g = groups.get(key) ?? groups.set(key, { ids: [], interpolation }).get(key)!;
    g.ids.push(k.id);
  }
  return [...groups.values()].map(({ ids, interpolation }) => ({ op: 'setInterpolation', ids, interpolation }));
}

const n = (v: number) => Number(v.toFixed(3));

/** The curve from (0, 0) to (1, 1) as an SVG path in a `size` square, y up. */
export const curvePath = (c: Cubic, size: number): string =>
  `M0 ${size} C${n(c.x1 * size)} ${n((1 - c.y1) * size)} ${n(c.x2 * size)} ${n((1 - c.y2) * size)} ${size} 0`;

function sampleCubic(u: number, p1: number, p2: number): number {
  const m = 1 - u;
  return 3 * m * m * u * p1 + 3 * m * u * u * p2 + u * u * u;
}

function sampleCubicDerivative(u: number, p1: number, p2: number): number {
  const m = 1 - u;
  return 3 * m * m * p1 + 6 * m * u * (p2 - p1) + 3 * u * u * (1 - p2);
}

/** Evaluates normalized easing factor at normalized segment progress `t` in [0, 1]. */
export function sampleInterpolation(interp: Interpolation, rawT: number): number {
  const t = Math.min(1, Math.max(0, rawT));
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  switch (interp.type) {
    case 'linear':
      return t;
    case 'hold':
      return 0;
    case 'cubic': {
      let u = t;
      for (let i = 0; i < 6; i++) {
        const err = sampleCubic(u, interp.x1, interp.x2) - t;
        const slope = sampleCubicDerivative(u, interp.x1, interp.x2);
        if (Math.abs(err) < 1e-5 || Math.abs(slope) < 1e-6) break;
        u = Math.min(1, Math.max(0, u - err / slope));
      }
      return sampleCubic(u, interp.y1, interp.y2);
    }
    case 'spring': {
      const m = Math.max(0.01, param(interp, 'mass'));
      const k = Math.max(0.01, param(interp, 'stiffness'));
      const c = Math.max(0, param(interp, 'damping'));
      const wn = Math.sqrt(k / m);
      const zeta = c / (2 * Math.sqrt(k * m));
      if (zeta < 1) {
        const wd = wn * Math.sqrt(1 - zeta * zeta);
        const env = Math.exp(-zeta * wn * t);
        return 1 - env * (Math.cos(wd * t) + (zeta * wn / wd) * Math.sin(wd * t));
      }
      const env = Math.exp(-wn * t);
      return 1 - env * (1 + wn * t);
    }
    case 'elastic': {
      const amp = Math.max(1, param(interp, 'amplitude'));
      const p = Math.max(0.01, param(interp, 'period'));
      const s = (p / (2 * Math.PI)) * Math.asin(1 / amp);
      const mode = interp.easing ?? 'easeOut';
      if (mode === 'easeIn') {
        const u = t - 1;
        return -(amp * Math.pow(2, 10 * u) * Math.sin(((u - s) * 2 * Math.PI) / p));
      }
      return amp * Math.pow(2, -10 * t) * Math.sin(((t - s) * 2 * Math.PI) / p) + 1;
    }
  }
}

/** Evaluates numeric property value at time `time` across sorted keyframes. */
export function evalNumericProperty(prop: KeyedInfo, time: number): number | null {
  const frames = prop.keyframes
    .filter((k) => typeof k.value === 'number')
    .sort((a, b) => a.time - b.time);
  if (frames.length === 0) return null;
  if (time <= frames[0].time) return frames[0].value as number;
  for (let i = 0; i < frames.length - 1; i++) {
    const a = frames[i];
    const b = frames[i + 1];
    if (time <= b.time) {
      const span = b.time - a.time;
      const frac = span > 1e-6 ? sampleInterpolation(a.interpolation, (time - a.time) / span) : 0;
      const va = a.value as number;
      const vb = b.value as number;
      return va + (vb - va) * frac;
    }
  }
  return frames[frames.length - 1].value as number;
}

export interface CurvePoint {
  time: number;
  value: number;
}

/** Samples a keyed numeric property over `[0, duration]` for global Value Graph plotting. */
export function projectValueCurve(prop: KeyedInfo, duration: number, sampleCount = 48): CurvePoint[] {
  if (!(duration > 0) || sampleCount < 2) return [];
  const out: CurvePoint[] = [];
  for (let i = 0; i < sampleCount; i++) {
    const time = (duration * i) / (sampleCount - 1);
    const val = evalNumericProperty(prop, time);
    if (val === null) return [];
    out.push({ time, value: val });
  }
  return out;
}

/** Computes finite-difference speed curve (`dValue / dt`, units/sec) over `[0, duration]`. */
export function projectSpeedCurve(prop: KeyedInfo, duration: number, sampleCount = 48): CurvePoint[] {
  const pts = projectValueCurve(prop, duration, sampleCount);
  if (pts.length < 2) return [];
  return pts.map((p, i) => {
    const prev = pts[Math.max(0, i - 1)];
    const next = pts[Math.min(pts.length - 1, i + 1)];
    const dt = next.time - prev.time;
    return { time: p.time, value: dt > 1e-6 ? (next.value - prev.value) / dt : 0 };
  });
}
