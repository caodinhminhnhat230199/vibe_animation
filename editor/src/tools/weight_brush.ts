import type { Command, Pt2, SkinWeightInfo } from '../core/types';

export type WeightBrushMode = 'add' | 'subtract' | 'smooth';

export interface BrushVertex {
  id: number;
  pos: Pt2;
  weights: readonly SkinWeightInfo[];
}

export interface WeightBrushStroke {
  center: Pt2;
  radius: number;
  boneId: number;
  strength: number; // 0..1
  mode: WeightBrushMode;
}

const MAX_WEIGHTS = 4;

/** Re-normalizes up to 4 non-zero weights so their sum equals 1 when non-empty. */
export function normalizeWeights(entries: readonly SkinWeightInfo[]): SkinWeightInfo[] {
  const positive = entries
    .filter((w) => Number.isFinite(w.weight) && w.weight > 1e-5)
    .sort((a, b) => b.weight - a.weight)
    .slice(0, MAX_WEIGHTS);
  const total = positive.reduce((s, w) => s + w.weight, 0);
  if (total <= 0) return [];
  return positive.map((w) => ({ boneId: w.boneId, weight: w.weight / total }));
}

/**
 * Computes `setVertexWeights` commands for every vertex inside `stroke.radius`,
 * applying smooth quadratic falloff (`(1 - (d/r)^2)^2`) and re-normalizing the 4-weight cap.
 */
export function applyWeightBrush(
  vertices: readonly BrushVertex[],
  stroke: WeightBrushStroke,
): Command[] {
  if (!(stroke.radius > 0) || !Number.isFinite(stroke.strength) || stroke.strength <= 0) return [];
  const cmds: Command[] = [];
  const strength = Math.min(1, Math.max(0, stroke.strength));

  for (const v of vertices) {
    const d = Math.hypot(v.pos[0] - stroke.center[0], v.pos[1] - stroke.center[1]);
    if (!Number.isFinite(d) || d >= stroke.radius) continue;
    const t = 1 - (d / stroke.radius) ** 2;
    const falloff = t * t * strength;
    if (falloff <= 1e-5) continue;

    const map = new Map<number, number>();
    for (const w of v.weights) {
      if (w.weight > 0) map.set(w.boneId, (map.get(w.boneId) ?? 0) + w.weight);
    }

    if (stroke.mode === 'add') {
      const cur = map.get(stroke.boneId) ?? 0;
      map.set(stroke.boneId, cur + falloff);
      // Scale competing bones down slightly so painting toward 1 converges smoothly.
      for (const [bid, val] of map) {
        if (bid !== stroke.boneId) map.set(bid, val * Math.max(0, 1 - falloff));
      }
    } else if (stroke.mode === 'subtract') {
      const cur = map.get(stroke.boneId) ?? 0;
      map.set(stroke.boneId, Math.max(0, cur - falloff));
    } else {
      // Smooth toward uniform average across bound bones of this vertex.
      const entries = [...map.entries()];
      if (entries.length === 0) continue;
      const avg = entries.reduce((s, [, w]) => s + w, 0) / entries.length;
      for (const [bid, val] of entries) {
        map.set(bid, val + (avg - val) * falloff);
      }
    }

    const next = normalizeWeights([...map.entries()].map(([boneId, weight]) => ({ boneId, weight })));
    const before = new Map(normalizeWeights([...v.weights]).map((w) => [w.boneId, w.weight]));
    if (next.length === before.size && next.every((w) => Math.abs(w.weight - (before.get(w.boneId) ?? -1)) < 1e-6)) continue;
    cmds.push({ op: 'setVertexWeights', vertexId: v.id, weights: next });
  }
  return cmds;
}
