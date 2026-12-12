import type { AnimationInfo, Command, Interpolation, KeyframeInfo } from '../core/types';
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
