import type { Command, NewObject, PaintInfo, ShapeInfo, StopInfo } from '../core/types';

const hex2 = (n: number) => n.toString(16).padStart(2, '0');

/** '#AARRGGBB' → '#rrggbb'. */
export const hexOf = (argb: string): string => `#${argb.slice(3, 9).toLowerCase()}`;

/** A 0–1 fraction in percent, to two decimals. */
export const pct = (v: number): number => Math.round(v * 1e4) / 100;

/** '#AARRGGBB' → alpha in percent, rounded. */
export const alphaOf = (argb: string): number => Math.round((parseInt(argb.slice(1, 3), 16) / 255) * 100);

/** ('#rrggbb', percent) → '#AARRGGBB'. `*255/100`, not `*2.55`: 50 × 2.55 is 127.4999… in floating point. */
export const toArgb = (hex: string, alphaPct: number): string =>
  `#${hex2(Math.round((Math.min(100, Math.max(0, alphaPct)) * 255) / 100))}${hex.slice(1)}`.toUpperCase();

/**
 * `argb` with a new '#rrggbb', keeping its alpha byte as is (no percent round trip), or a '#rrggbbaa' with its own.
 */
export const withHex = (argb: string, hex: string): string =>
  `#${hex.slice(7, 9) || argb.slice(1, 3)}${hex.slice(1, 7)}`.toUpperCase();

/** Typed hex ('3b5bdb', '#3B5BDB', short 'abc') → '#rrggbb'; with alpha ('#rrggbbaa', 'rgba') → '#rrggbbaa'; else null. */
export function parseHex(text: string): string | null {
  const m = /^#?([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(text.trim());
  if (!m) return null;
  const h = m[1].toLowerCase();
  return `#${h.length <= 4 ? [...h].map((c) => c + c).join('') : h}`;
}

/** Stops in rendered order: by position clamped to 0–1, stable for ties (file order). */
export const sortStops = (stops: StopInfo[]): StopInfo[] =>
  [...stops].sort((a, b) => Math.min(1, Math.max(0, a.position)) - Math.min(1, Math.max(0, b.position)));

const solid = (color: string): NewObject => ({ type: 'SolidColor', props: { color } });

/** A Fill with the default gray; `index` (the first Stroke's sibling index) keeps it under the strokes. */
export const newFill = (shape: number, index?: number): Command => ({
  op: 'create', object: { type: 'Fill', parentId: shape, children: [solid('#FFD9D9D9')] }, ...(index === undefined ? {} : { index }),
});

export const newStroke = (shape: number): Command =>
  ({ op: 'create', object: { type: 'Stroke', parentId: shape, props: { thickness: 1 }, children: [solid('#FF000000')] } });

export const newTrim = (stroke: number): Command => ({ op: 'create', object: { type: 'TrimPath', parentId: stroke } });

export const newDash = (stroke: number): Command => {
  const segment: NewObject = { type: 'DashSegment', props: { length: 10 } };
  return { op: 'create', object: { type: 'Dash', parentId: stroke, children: [segment, { ...segment }] } };
};

/**
 * Replaces `old` under `owner` with a new paint of `type` in one batch (Call 19). Gradient geometry takes the box
 * defaults (±50 without a box). Linear ⇄ radial keeps the stops; from a solid color the stops are [color, color at
 * alpha 0]. The color is the solid color, the first stop in rendered order, or `fallback` without a paint.
 */
export function swapPaint(owner: number, old: PaintInfo | null, type: PaintInfo['type'], box: ShapeInfo['box'], fallback = '#FFD9D9D9'): Command[] {
  if (old?.type === type) return [];
  const color = !old ? fallback : old.type === 'SolidColor' ? old.color : sortStops(old.stops)[0]?.color ?? fallback;
  const [x0, y0, x1, y1] = box ?? [-50, -50, 50, 50];
  const [cx, cy] = [(x0 + x1) / 2, (y0 + y1) / 2];
  const stop = (position: number, c: string): NewObject => ({ type: 'GradientStop', props: { position, color: c } });
  const stops = old && old.type !== 'SolidColor'
    ? old.stops.map((s) => stop(s.position, s.color))
    : [stop(0, color), stop(1, `#00${color.slice(3)}`)];
  const object: NewObject = type === 'SolidColor'
    ? { ...solid(color), parentId: owner }
    : type === 'LinearGradient'
      ? { type, parentId: owner, props: { startX: x0, startY: cy, endX: x1, endY: cy }, children: stops }
      : { type, parentId: owner, props: { centerX: cx, centerY: cy, radius: Math.max(x1 - x0, y1 - y0) / 2 }, children: stops };
  return [...(old ? [{ op: 'delete', id: old.id } as const] : []), { op: 'create', object }];
}
