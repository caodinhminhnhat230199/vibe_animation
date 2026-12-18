import type { TreeNode } from '../core/types';

export type Zone = 'above' | 'below' | 'into';

/** Depth-first rows, each level's children top first (reverse file order, as Figma); children of collapsed ids hidden. */
export function rows(tree: TreeNode | null, collapsed: ReadonlySet<number>): { node: TreeNode; depth: number }[] {
  const out: { node: TreeNode; depth: number }[] = [];
  const walk = (node: TreeNode, depth: number) => {
    out.push({ node, depth });
    if (collapsed.has(node.id)) return;
    for (let i = node.children.length - 1; i >= 0; i--) walk(node.children[i], depth + 1);
  };
  if (tree) walk(tree, 0);
  return out;
}

/** Drop zone under the pointer: containers split into quarters (above, into ×2, below), other rows into halves. */
export function zoneAt(offsetY: number, height: number, container: boolean): Zone {
  if (!container) return offsetY < height / 2 ? 'above' : 'below';
  if (offsetY < height / 4) return 'above';
  return offsetY > (height * 3) / 4 ? 'below' : 'into';
}

/** The `place` target for dropping `drag` on `over`, or null when the drop is not allowed. */
export function dropTarget(tree: TreeNode, drag: number[], over: number, zone: Zone): { parentId: number; index?: number } | null {
  // Path from the root to `over`; null when it is missing.
  const find = (n: TreeNode, path: TreeNode[]): TreeNode[] | null =>
    n.id === over ? [...path, n] : n.children.reduce<TreeNode[] | null>((hit, c) => hit ?? find(c, [...path, n]), null);
  const path = find(tree, []);
  if (!path || path.some((n) => drag.includes(n.id))) return null;
  if (zone === 'into') return { parentId: over };
  const parent = path.at(-2);
  if (!parent) return null; // above/below the root
  const i = parent.children.filter((c) => !drag.includes(c.id)).findIndex((c) => c.id === over);
  return { parentId: parent.id, index: zone === 'above' ? i + 1 : i };
}

/** The bottom row of `node`'s visible subtree: rows list children top first, so it follows each first child in file order. */
export function lastRow(node: TreeNode, collapsed: ReadonlySet<number>): number {
  let n = node;
  while (n.children.length > 0 && !collapsed.has(n.id)) n = n.children[0];
  return n.id;
}

/**
 * Depth-first rows filtered by a search string (case-insensitive substring match on `name` or `type`).
 * Matching nodes preserve all of their ancestors (auto-expanded while filtering).
 */
export function filterRows(
  tree: TreeNode | null,
  collapsed: ReadonlySet<number>,
  query: string,
): { node: TreeNode; depth: number }[] {
  const q = query.trim().toLowerCase();
  if (!q) return rows(tree, collapsed);
  if (!tree) return [];
  const keep = new Set<number>();
  const mark = (node: TreeNode): boolean => {
    const selfMatch = node.name.toLowerCase().includes(q) || node.type.toLowerCase().includes(q);
    let childMatch = false;
    for (const c of node.children) {
      if (mark(c)) childMatch = true;
    }
    if (selfMatch || childMatch) {
      keep.add(node.id);
      return true;
    }
    return false;
  };
  mark(tree);
  const out: { node: TreeNode; depth: number }[] = [];
  const walk = (node: TreeNode, depth: number) => {
    if (!keep.has(node.id)) return;
    out.push({ node, depth });
    for (let i = node.children.length - 1; i >= 0; i--) walk(node.children[i], depth + 1);
  };
  walk(tree, 0);
  return out;
}

/** Contiguous range of visible row IDs between `anchorId` and `targetId` (inclusive). */
export function selectRange(visibleIds: number[], anchorId: number | undefined, targetId: number): number[] {
  if (anchorId === undefined) return [targetId];
  const a = visibleIds.indexOf(anchorId);
  const b = visibleIds.indexOf(targetId);
  if (a < 0 || b < 0) return [targetId];
  const [lo, hi] = a <= b ? [a, b] : [b, a];
  return visibleIds.slice(lo, hi + 1);
}

/** Every collapsible node id under `tree` (excluding the root Artboard so its children remain accessible). */
export function collectCollapsible(tree: TreeNode | null): Set<number> {
  const out = new Set<number>();
  if (!tree) return out;
  const walk = (n: TreeNode, depth: number) => {
    if (depth > 0 && n.children.length > 0) out.add(n.id);
    for (const c of n.children) walk(c, depth + 1);
  };
  walk(tree, 0);
  return out;
}
