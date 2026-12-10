import type { Command, NewObject, PaintInfo, ShapeInfo } from '../core/types';

const hex2 = (n: number) => n.toString(16).padStart(2, '0');

/** '#AARRGGBB' → '#rrggbb'. */
export const hexOf = (argb: string): string => `#${argb.slice(3, 9).toLowerCase()}`;

/** '#AARRGGBB' → alpha in percent, rounded. */
export const alphaOf = (argb: string): number => Math.round((parseInt(argb.slice(1, 3), 16) / 255) * 100);

/** ('#rrggbb', percent) → '#AARRGGBB'. */
export const toArgb = (hex: string, alphaPct: number): string =>
  `#${hex2(Math.round((Math.min(100, Math.max(0, alphaPct)) * 255) / 100))}${hex.slice(1)}`.toUpperCase();

/** Typed hex ('3b5bdb', '#3B5BDB', short 'abc') → '#rrggbb', or null. */
export function parseHex(text: string): string | null {
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text.trim());
  if (!m) return null;
  const h = m[1].toLowerCase();
  return `#${h.length === 3 ? [...h].map((c) => c + c).join('') : h}`;
}

const solid = (color: string): NewObject => ({ type: 'SolidColor', props: { color } });

export const newFill = (shape: number): Command =>
  ({ op: 'create', object: { type: 'Fill', parentId: shape, children: [solid('#FFD9D9D9')] } });

export const newStroke = (shape: number): Command =>
  ({ op: 'create', object: { type: 'Stroke', parentId: shape, props: { thickness: 1 }, children: [solid('#FF000000')] } });

export const newTrim = (stroke: number): Command => ({ op: 'create', object: { type: 'TrimPath', parentId: stroke } });

export const newDash = (stroke: number): Command => {
  const segment: NewObject = { type: 'DashSegment', props: { length: 10 } };
  return { op: 'create', object: { type: 'Dash', parentId: stroke, children: [segment, { ...segment }] } };
};

/**
 * Replaces `old` under `owner` with a new paint of `type` in one batch (Call 19). The new paint takes the box
 * defaults (±50 without a box) and the current color: the solid color, or the first stop.
 */
export function swapPaint(owner: number, old: PaintInfo | null, type: PaintInfo['type'], box: ShapeInfo['box']): Command[] {
  if (old?.type === type) return [];
  const color = !old ? '#FFD9D9D9' : old.type === 'SolidColor' ? old.color : old.stops[0]?.color ?? '#FF000000';
  const [x0, y0, x1, y1] = box ?? [-50, -50, 50, 50];
  const [cx, cy] = [(x0 + x1) / 2, (y0 + y1) / 2];
  const stops: NewObject[] = [
    { type: 'GradientStop', props: { position: 0, color } },
    { type: 'GradientStop', props: { position: 1, color: `#00${color.slice(3)}` } },
  ];
  const object: NewObject = type === 'SolidColor'
    ? { ...solid(color), parentId: owner }
    : type === 'LinearGradient'
      ? { type, parentId: owner, props: { startX: x0, startY: cy, endX: x1, endY: cy }, children: stops }
      : { type, parentId: owner, props: { centerX: cx, centerY: cy, radius: Math.max(x1 - x0, y1 - y0) / 2 }, children: stops };
  return [...(old ? [{ op: 'delete', id: old.id } as const] : []), { op: 'create', object }];
}
