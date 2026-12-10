import type { Pt2, Rect } from '../core/types';

// Call 14, artboard space. A guide on axis 'x' is the vertical line x = at, from y = from to y = to.
export interface Guide { axis: 'x' | 'y'; at: number; from: number; to: number }
export interface Snap { dx: number; dy: number; guides: Guide[] }

/** Start, center and end of a rect along axis `i`. */
const lines = (r: Rect, i: 0 | 1) => [r[i], r[i] + r[i + 2] / 2, r[i] + r[i + 2]];

/**
 * The smallest move ≤ threshold putting a box line on a target line. Ties go to the earlier target, then to its
 * earlier line (x0 < cx < x1), then to the box's earlier line.
 */
function nearest(box: Rect, targets: Rect[], threshold: number, i: 0 | 1): { d: number; at: number; target: Rect } | null {
  let best: { d: number; at: number; target: Rect } | null = null;
  for (const target of targets) {
    for (const at of lines(target, i)) {
      for (const b of lines(box, i)) {
        const d = at - b;
        if (Math.abs(d) <= threshold && (!best || Math.abs(d) < Math.abs(best.d))) best = { d, at, target };
      }
    }
  }
  return best;
}

/**
 * Snaps the box's lines to the targets' lines per axis; an axis without one rounds x0/y0 to a whole pixel. The
 * `lock` axis (⇧ holds it still) neither moves nor shows a guide.
 */
export function snapBox(box: Rect, targets: Rect[], threshold: number, lock: Guide['axis'] | null = null): Snap {
  const axis = (i: 0 | 1) => (lock === (i === 0 ? 'x' : 'y') ? null : nearest(box, targets, threshold, i));
  const hits = [axis(0), axis(1)];
  const [dx, dy] = hits.map((h, i) => (h ? h.d : lock === (i === 0 ? 'x' : 'y') ? 0 : Math.round(box[i]) - box[i]));
  const s: Rect = [box[0] + dx, box[1] + dy, box[2], box[3]];
  const guides = hits.flatMap((h, i): Guide[] => {
    if (!h) return [];
    const j = 1 - i; // the guide spans the snapped box and the target along the other axis
    const from = Math.min(s[j], h.target[j]);
    const to = Math.max(s[j] + s[j + 2], h.target[j] + h.target[j + 2]);
    return [{ axis: i === 0 ? 'x' : 'y', at: h.at, from, to }];
  });
  return { dx, dy, guides };
}

/** A point snaps as a zero-size box. */
export function snapPoint(p: Pt2, targets: Rect[], threshold: number): { p: Pt2; guides: Guide[] } {
  const s = snapBox([p[0], p[1], 0, 0], targets, threshold);
  return { p: [p[0] + s.dx, p[1] + s.dy], guides: s.guides };
}
