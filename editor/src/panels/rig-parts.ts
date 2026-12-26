import type { Pt2 } from '../core/types';
import { simplify } from '../tools/brush';

/** A part of the picture: `outline` and `joint` in picture pixels, `parent` the key of an earlier part. */
export interface Part { key: number; name: string; outline: Pt2[]; parent: number | null; joint: Pt2 | null }

export const MAX_PARTS = 16;
export const PART_NAMES = ['Body', 'Head', 'Left arm', 'Right arm', 'Left leg', 'Right leg', 'Tail', 'Hair'];
const MAX_POINTS = 64; // of one outline in the core

/** A drawn loop as an outline the core takes, or null when it is too small to be one. */
export function outlineOf(drawn: readonly Pt2[], [w, h]: Pt2): Pt2[] | null {
  if (drawn.length < 3) return null;
  const size = Math.max(w, h);
  const points = simplify(drawn.map(([x, y]) => [Math.min(w, Math.max(0, x)), Math.min(h, Math.max(0, y)), 1]), size / 500, MAX_POINTS);
  const area = Math.abs(points.reduce((sum, [x, y], i) => {
    const [nx, ny] = points[(i + 1) % points.length];
    return sum + x * ny - nx * y;
  }, 0)) / 2;
  return points.length >= 3 && area > (size / 100) ** 2 ? points.map(([x, y]) => [x, y]) : null;
}

/** `parts` without `key`; the parts joined to it join its own parent. */
export function removePart(parts: readonly Part[], key: number): Part[] {
  const gone = parts.find((p) => p.key === key);
  return parts.filter((p) => p !== gone).map((p) => (p.parent === key ? { ...p, parent: gone?.parent ?? null } : p));
}

/** The arguments of the core's `rig_character`. */
export function rigArgs(parts: readonly Part[], [w, h]: Pt2, at: Pt2) {
  const unit = ([x, y]: Pt2): Pt2 => [Math.min(1, Math.max(0, x / w)), Math.min(1, Math.max(0, y / h))];
  return {
    name: 'Character', at, fit: 'artboard',
    parts: parts.map((p, i) => {
      const parent = parts.findIndex((q) => q.key === p.parent);
      return {
        name: p.name.trim() || `Part ${i + 1}`, outline: p.outline.map(unit),
        ...(parent >= 0 && { parent }), ...(p.joint && { pivot: unit(p.joint) }),
      };
    }),
  };
}
