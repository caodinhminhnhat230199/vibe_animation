import type { Command, Rect } from '../core/types';

export type AlignOp =
  | 'left'
  | 'centerH'
  | 'right'
  | 'top'
  | 'centerV'
  | 'bottom'
  | 'distributeH'
  | 'distributeV';

export interface NodeBox {
  id: number;
  aabb: Rect;
}

/**
 * Computes per-node translation deltas `(dx, dy)` for alignment or distribution.
 * - Single node aligns against `reference` (typically the artboard).
 * - Multi-node aligns against the selection's combined bounding box.
 * - Distribution requires >= 3 nodes and spaces interior edges evenly between the two outer nodes.
 */
export function computeAlignDeltas(
  boxes: readonly NodeBox[],
  reference: Rect | null,
  op: AlignOp,
): { id: number; dx: number; dy: number }[] {
  if (boxes.length === 0) return [];
  if (op === 'distributeH' || op === 'distributeV') {
    if (boxes.length < 3) return [];
    const axis = op === 'distributeH' ? 0 : 1;
    const sizeIdx = axis + 2;
    const sorted = [...boxes].sort((a, b) => a.aabb[axis] - b.aabb[axis]);
    const first = sorted[0].aabb;
    const last = sorted[sorted.length - 1].aabb;
    const totalSpan = last[axis] + last[sizeIdx] - first[axis];
    const sumSizes = sorted.reduce((acc, item) => acc + item.aabb[sizeIdx], 0);
    const gap = (totalSpan - sumSizes) / (sorted.length - 1);
    let cursor = first[axis] + first[sizeIdx] + gap;
    const out: { id: number; dx: number; dy: number }[] = [];
    for (let i = 1; i < sorted.length - 1; i++) {
      const item = sorted[i];
      const delta = cursor - item.aabb[axis];
      if (Math.abs(delta) > 1e-4) {
        out.push({ id: item.id, dx: axis === 0 ? delta : 0, dy: axis === 1 ? delta : 0 });
      }
      cursor += item.aabb[sizeIdx] + gap;
    }
    return out;
  }

  let ref: Rect;
  if (boxes.length === 1) {
    if (!reference) return [];
    ref = reference;
  } else {
    const x0 = Math.min(...boxes.map((b) => b.aabb[0]));
    const y0 = Math.min(...boxes.map((b) => b.aabb[1]));
    const x1 = Math.max(...boxes.map((b) => b.aabb[0] + b.aabb[2]));
    const y1 = Math.max(...boxes.map((b) => b.aabb[1] + b.aabb[3]));
    ref = [x0, y0, x1 - x0, y1 - y0];
  }

  const out: { id: number; dx: number; dy: number }[] = [];
  for (const { id, aabb: [x, y, w, h] } of boxes) {
    let dx = 0;
    let dy = 0;
    switch (op) {
      case 'left': dx = ref[0] - x; break;
      case 'centerH': dx = ref[0] + ref[2] / 2 - (x + w / 2); break;
      case 'right': dx = ref[0] + ref[2] - (x + w); break;
      case 'top': dy = ref[1] - y; break;
      case 'centerV': dy = ref[1] + ref[3] / 2 - (y + h / 2); break;
      case 'bottom': dy = ref[1] + ref[3] - (y + h); break;
    }
    if (Math.abs(dx) > 1e-4 || Math.abs(dy) > 1e-4) out.push({ id, dx, dy });
  }
  return out;
}

/** Converts align/distribute deltas into one atomic transform command batch. */
export function alignCommands(
  boxes: readonly NodeBox[],
  reference: Rect | null,
  op: AlignOp,
): Command[] {
  return computeAlignDeltas(boxes, reference, op).map(({ id, dx, dy }) => ({
    op: 'transform',
    ids: [id],
    matrix: [1, 0, 0, 1, dx, dy],
  }));
}

export type FlipAxis = 'x' | 'y';

/** Mirrors `ids` left to right (`x`) or top to bottom (`y`) about the center of their box. */
export function flipCommands(bounds: { aabb: Rect } | null, ids: number[], axis: FlipAxis): Command[] {
  if (!bounds) return [];
  const [x, y, w, h] = bounds.aabb;
  return [{ op: 'transform', ids, matrix: axis === 'x' ? [-1, 0, 0, 1, 2 * x + w, 0] : [1, 0, 0, -1, 0, 2 * y + h] }];
}
