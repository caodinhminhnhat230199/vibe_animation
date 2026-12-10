import type { Matrix, Pt2 } from '../core/types';

// Artboard space. A box is a parallelogram (tl, tr, br, bl = bounds.obb.corners); it may be mirrored or skewed.
export type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w';
export type Box = [Pt2, Pt2, Pt2, Pt2];

/** Handle positions in the box's unit square. Corners first: they win ties. */
const UNIT: Record<Handle, Pt2> = {
  nw: [0, 0], ne: [1, 0], se: [1, 1], sw: [0, 1], n: [0.5, 0], e: [1, 0.5], s: [0.5, 1], w: [0, 0.5],
};
const HANDLES = Object.keys(UNIT) as Handle[];
const CORNERS: Handle[] = ['nw', 'ne', 'se', 'sw'];

export const sub = (a: Pt2, b: Pt2): Pt2 => [a[0] - b[0], a[1] - b[1]];
const cross = (a: Pt2, b: Pt2) => a[0] * b[1] - a[1] * b[0];
const dist = (a: Pt2, b: Pt2) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const axes = (box: Box): [Pt2, Pt2] => [sub(box[1], box[0]), sub(box[3], box[0])];

/** `multiply(l, r)` applies `r`, then `l`. */
export function multiply(l: Matrix, r: Matrix): Matrix {
  return [
    l[0] * r[0] + l[2] * r[1], l[1] * r[0] + l[3] * r[1],
    l[0] * r[2] + l[2] * r[3], l[1] * r[2] + l[3] * r[3],
    l[0] * r[4] + l[2] * r[5] + l[4], l[1] * r[4] + l[3] * r[5] + l[5],
  ];
}

export const translate = (dx: number, dy: number): Matrix => [1, 0, 0, 1, dx, dy];

/** `o + s·u + t·v`. */
const point = (o: Pt2, [u, v]: [Pt2, Pt2], [s, t]: Pt2): Pt2 => [o[0] + s * u[0] + t * v[0], o[1] + s * u[1] + t * v[1]];

/** (s, t) with `p = tl + s·u + t·v`; the frame must be regular. */
function local(o: Pt2, [u, v]: [Pt2, Pt2], p: Pt2): Pt2 {
  const d = sub(p, o);
  const det = cross(u, v);
  return [cross(d, v) / det, cross(u, d) / det];
}

/** Box axes (u, v); a zero or parallel axis falls back to the other one turned 90°, else to the unit axes. */
function frame(box: Box): [Pt2, Pt2] {
  let [u, v] = axes(box);
  if (u[0] === 0 && u[1] === 0) u = [v[1], -v[0]];
  if (cross(u, v) === 0) v = [-u[1], u[0]];
  return cross(u, v) === 0 ? [[1, 0], [0, 1]] : [u, v];
}

export function handlePoints(box: Box): Record<Handle, Pt2> {
  return Object.fromEntries(HANDLES.map((h) => [h, point(box[0], axes(box), UNIT[h])])) as Record<Handle, Pt2>;
}

/** False for a degenerate (zero-area) box. */
export function insideBox(box: Box, p: Pt2): boolean {
  const f = axes(box);
  if (cross(f[0], f[1]) === 0) return false;
  const [s, t] = local(box[0], f, p);
  return s >= 0 && s <= 1 && t >= 0 && t <= 1;
}

function nearest(points: Record<Handle, Pt2>, among: Handle[], p: Pt2, radius: number): Handle | null {
  let best: Handle | null = null;
  let bestD = radius;
  for (const h of among) {
    const d = dist(points[h], p);
    if (d < bestD || (best === null && d === bestD)) [best, bestD] = [h, d];
  }
  return best;
}

/** Resize within 6 screen px of a handle, rotate within 16 of a corner outside the box. */
export function pickHandle(box: Box, p: Pt2, zoom: number): { kind: 'resize' | 'rotate'; handle: Handle } | null {
  const points = handlePoints(box);
  const resize = nearest(points, HANDLES, p, 6 / zoom);
  if (resize) return { kind: 'resize', handle: resize };
  const rotate = insideBox(box, p) ? null : nearest(points, CORNERS, p, 16 / zoom);
  return rotate ? { kind: 'rotate', handle: rotate } : null;
}

/** Scales about the handle opposite `handle` (or the center) so the grabbed point follows `from → to`. */
export function resizeMatrix(
  box: Box, handle: Handle, from: Pt2, to: Pt2, o: { proportional?: boolean; fromCenter?: boolean },
): Matrix {
  const [u, v] = frame(box);
  const f = local(box[0], [u, v], from);
  const q = local(box[0], [u, v], to);
  const h = UNIT[handle];
  const a: Pt2 = o.fromCenter ? [0.5, 0.5] : [1 - h[0], 1 - h[1]];
  const axis = (i: 0 | 1) => (h[i] === 0.5 || Math.abs(f[i] - a[i]) < 1e-9 ? 1 : (q[i] - a[i]) / (f[i] - a[i]));
  let [sx, sy] = [axis(0), axis(1)];
  if (o.proportional) {
    // Edges: the other axis scales by |s| about its center (an edge's anchor is already centered on it).
    if (h[0] === 0.5) sx = Math.abs(sy);
    else if (h[1] === 0.5) sy = Math.abs(sx);
    else {
      const m = Math.max(Math.abs(sx), Math.abs(sy));
      [sx, sy] = [sx < 0 ? -m : m, sy < 0 ? -m : m];
    }
  }
  const b: Matrix = [u[0], u[1], v[0], v[1], 0, 0];
  const det = cross(u, v);
  const inv: Matrix = [v[1] / det, -u[1] / det, -v[0] / det, u[0] / det, 0, 0];
  const [ax, ay] = point(box[0], [u, v], a);
  const scale = multiply(b, multiply([sx, 0, 0, sy, 0, 0], inv));
  return multiply(translate(ax, ay), multiply(scale, translate(-ax, -ay)));
}

/** Rotates about the box center by the angle from `from` to `to`; `snap` rounds the box's resulting rotation to 15°. */
export function rotateMatrix(box: Box, from: Pt2, to: Pt2, snap: boolean): Matrix {
  const c: Pt2 = [(box[0][0] + box[2][0]) / 2, (box[0][1] + box[2][1]) / 2];
  const angle = (p: Pt2) => Math.atan2(p[1] - c[1], p[0] - c[0]);
  let delta = angle(to) - angle(from);
  if (snap) {
    const [u] = axes(box);
    const r0 = Math.atan2(u[1], u[0]);
    const step = Math.PI / 12;
    delta = Math.round((r0 + delta) / step) * step - r0;
  }
  return rotateAbout(c, delta);
}

/** The inverse transform, or null when `m` is singular or not finite. */
export function invert([a, b, c, d, e, f]: Matrix): Matrix | null {
  const det = a * d - b * c;
  if (det === 0 || !Number.isFinite(det)) return null;
  return [d / det, -b / det, -c / det, a / det, (c * f - d * e) / det, (b * e - a * f) / det];
}

export const mapPoint = ([a, b, c, d, e, f]: Matrix, [x, y]: Pt2): Pt2 => [a * x + c * y + e, b * x + d * y + f];

/** Rotation by `angle` radians about `c`; positive turns clockwise on screen (our rotation sign). */
export function rotateAbout([cx, cy]: Pt2, angle: number): Matrix {
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  return [cos, sin, -sin, cos, cx - cos * cx + sin * cy, cy - sin * cx - cos * cy];
}
