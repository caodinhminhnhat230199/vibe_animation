import type { Pt2, Rect } from '../core/types';

// Call 14, artboard space. A guide on axis 'x' is the vertical line x = at, from y = from to y = to.
export interface Guide { axis: 'x' | 'y'; at: number; from: number; to: number }
export interface Snap { dx: number; dy: number; guides: Guide[] }
export interface SpacingLine { axis: 'x' | 'y'; from: number; to: number; at: number; distance: number }

export const SNAP_EPS = 1e-4;

/** Start, center and end of a rect along axis `i`. */
const lines = (r: Rect, i: 0 | 1) => [r[i], r[i] + r[i + 2] / 2, r[i] + r[i + 2]];

/**
 * The smallest move ≤ threshold putting a box line on a target line. Ties (within SNAP_EPS) go to the
 * earlier target, then to its earlier line (x0 < cx < x1), then to the box's earlier line.
 */
function nearest(box: Rect, targets: Rect[], threshold: number, i: 0 | 1): { d: number; at: number; target: Rect } | null {
  let best: { d: number; at: number; target: Rect } | null = null;
  for (const target of targets) {
    for (const at of lines(target, i)) {
      for (const b of lines(box, i)) {
        const d = at - b;
        const ad = Math.abs(d);
        if (ad <= threshold + SNAP_EPS && (!best || ad < Math.abs(best.d) - SNAP_EPS)) {
          best = { d, at, target };
        }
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

/** A point snaps as a zero-size box, optionally locking one axis so it neither shifts nor emits guides. */
export function snapPoint(
  p: Pt2,
  targets: Rect[],
  threshold: number,
  lock: Guide['axis'] | null = null,
): { p: Pt2; guides: Guide[] } {
  const s = snapBox([p[0], p[1], 0, 0], targets, threshold, lock);
  return { p: [p[0] + s.dx, p[1] + s.dy], guides: s.guides };
}

/**
 * Smart distance lines (Alt-hover) between `selected` and `target` in artboard space.
 * When `selected` is inside `target`, emits inset distances on all 4 sides; otherwise emits horizontal/vertical gap lines.
 */
export function computeSmartSpacing(selected: Rect, target: Rect): SpacingLine[] {
  const [sx, sy, sw, sh] = selected;
  const [tx, ty, tw, th] = target;
  const sx2 = sx + sw;
  const sy2 = sy + sh;
  const tx2 = tx + tw;
  const ty2 = ty + th;
  const out: SpacingLine[] = [];

  const inside = sx >= tx - SNAP_EPS && sy >= ty - SNAP_EPS && sx2 <= tx2 + SNAP_EPS && sy2 <= ty2 + SNAP_EPS;
  if (inside) {
    const midY = sy + sh / 2;
    const midX = sx + sw / 2;
    if (sx - tx > 0.5) out.push({ axis: 'x', from: tx, to: sx, at: midY, distance: sx - tx });
    if (tx2 - sx2 > 0.5) out.push({ axis: 'x', from: sx2, to: tx2, at: midY, distance: tx2 - sx2 });
    if (sy - ty > 0.5) out.push({ axis: 'y', from: ty, to: sy, at: midX, distance: sy - ty });
    if (ty2 - sy2 > 0.5) out.push({ axis: 'y', from: sy2, to: ty2, at: midX, distance: ty2 - sy2 });
    return out;
  }

  const overlapY0 = Math.max(sy, ty);
  const overlapY1 = Math.min(sy2, ty2);
  const yAt = overlapY1 >= overlapY0 ? (overlapY0 + overlapY1) / 2 : sy + sh / 2;
  if (sx2 < tx - 0.5) {
    out.push({ axis: 'x', from: sx2, to: tx, at: yAt, distance: tx - sx2 });
  } else if (tx2 < sx - 0.5) {
    out.push({ axis: 'x', from: tx2, to: sx, at: yAt, distance: sx - tx2 });
  }

  const overlapX0 = Math.max(sx, tx);
  const overlapX1 = Math.min(sx2, tx2);
  const xAt = overlapX1 >= overlapX0 ? (overlapX0 + overlapX1) / 2 : sx + sw / 2;
  if (sy2 < ty - 0.5) {
    out.push({ axis: 'y', from: sy2, to: ty, at: xAt, distance: ty - sy2 });
  } else if (ty2 < sy - 0.5) {
    out.push({ axis: 'y', from: ty2, to: sy, at: xAt, distance: sy - ty2 });
  }

  return out;
}
