import type { AnimationInfo, InputInfo, LayerInfo, Pt2, StateInfo, StateKind } from '../core/types';
import type { Camera } from '../store/ui';
import { zoomToRect } from '../viewport/camera';

export const NODE_W = 120;
export const NODE_H = 36;

export interface GraphNode { id: number; kind: StateKind; x: number; y: number; label: string; fixed: boolean }
export interface GraphEdge { id: number; from: number; to: number; path: string; mid: Pt2; label: string }

const z = (n: number) => (n === 0 ? 0 : n);

function stateLabel(s: StateInfo, anims: Map<number, string>, inputs: Map<number, string>): string {
  switch (s.kind) {
    case 'entry': return 'Entry';
    case 'any': return 'Any State';
    case 'exit': return 'Exit';
    case 'animation': return (s.animationId !== undefined ? anims.get(s.animationId) : undefined) ?? '?';
    case 'blend1D': return `Blend ${(s.inputId !== undefined ? inputs.get(s.inputId) : undefined) ?? '?'}`;
  }
}

export function graphNodes(layer: LayerInfo, anims: AnimationInfo[], inputs: InputInfo[]): GraphNode[] {
  const animMap = new Map(anims.map((a) => [a.id, a.name || `Untitled #${a.id}`]));
  const inputMap = new Map(inputs.map((i) => [i.id, i.name]));
  return layer.states.map((s) => ({
    id: s.id,
    kind: s.kind,
    x: s.x,
    y: s.y,
    label: stateLabel(s, animMap, inputMap),
    fixed: s.kind === 'entry' || s.kind === 'any' || s.kind === 'exit',
  }));
}

export function border(n: GraphNode, toward: Pt2): Pt2 {
  const dx = toward[0] - n.x;
  const dy = toward[1] - n.y;
  if (dx === 0 && dy === 0) return [z(n.x), z(n.y)];
  const s = Math.max(Math.abs(dx) / (NODE_W / 2), Math.abs(dy) / (NODE_H / 2));
  return [z(n.x + dx / s), z(n.y + dy / s)];
}

export function edgePath(a: GraphNode, b: GraphNode, offset: number): { path: string; mid: Pt2 } {
  if (a.id === b.id) {
    const { x, y } = a;
    return {
      path: `M${z(x - 10)} ${z(y - 18)} C${z(x - 30)} ${z(y - 60)} ${z(x + 30)} ${z(y - 60)} ${z(x + 10)} ${z(y - 18)}`,
      mid: [z(x), z(y - 48)],
    };
  }
  const [p0x, p0y] = border(a, [b.x, b.y]);
  const [p1x, p1y] = border(b, [a.x, a.y]);
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const len = Math.hypot(dx, dy) || 1;
  const nx = (-dy / len) * offset;
  const ny = (dx / len) * offset;
  const x0 = z(p0x + nx);
  const y0 = z(p0y + ny);
  const x1 = z(p1x + nx);
  const y1 = z(p1y + ny);
  return { path: `M${x0} ${y0} L${x1} ${y1}`, mid: [z((x0 + x1) / 2), z((y0 + y1) / 2)] };
}

export function graphEdges(layer: LayerInfo, nodes: GraphNode[]): GraphEdge[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const pairs = new Set(layer.transitions.map((t) => `${t.from}:${t.to}`));
  const edges: GraphEdge[] = [];
  for (const t of layer.transitions) {
    const a = byId.get(t.from);
    const b = byId.get(t.to);
    if (!a || !b) continue;
    const offset = a.id !== b.id && pairs.has(`${b.id}:${a.id}`) ? 6 : 0;
    const { path, mid } = edgePath(a, b, offset);
    edges.push({ id: t.id, from: t.from, to: t.to, path, mid, label: `${a.label} → ${b.label}` });
  }
  return edges;
}

export function nodeAt(nodes: GraphNode[], p: Pt2): GraphNode | null {
  for (let i = nodes.length - 1; i >= 0; i--) {
    const n = nodes[i];
    if (Math.abs(p[0] - n.x) <= NODE_W / 2 && Math.abs(p[1] - n.y) <= NODE_H / 2) return n;
  }
  return null;
}

export function fitView(nodes: GraphNode[], w: number, h: number): Camera {
  if (nodes.length === 0) return { x: 0, y: 0, zoom: 1 };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const n of nodes) {
    minX = Math.min(minX, n.x - NODE_W / 2);
    minY = Math.min(minY, n.y - NODE_H / 2);
    maxX = Math.max(maxX, n.x + NODE_W / 2);
    maxY = Math.max(maxY, n.y + NODE_H / 2);
  }
  return zoomToRect([minX, minY, maxX - minX, maxY - minY], w, h, 24);
}
