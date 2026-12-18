import type { EditorCore } from '../core/editor-core';
import type { Pt2, TreeNode } from '../core/types';
import { invert, mapPoint } from './handles';

export interface CreationTarget {
  parentId: number;
  toLocal: (pt: Pt2) => Pt2;
}

function findNode(tree: TreeNode | null, id: number): TreeNode | null {
  if (!tree) return null;
  if (tree.id === id) return tree;
  for (const child of tree.children) {
    const hit = findNode(child, id);
    if (hit) return hit;
  }
  return null;
}

/**
 * Resolves the parent container (`Group` when uniquely selected, else `boardId`) and a converter
 * from artboard coordinates into the posed parent's local coordinates.
 */
export function resolveCreationTarget(
  core: Partial<Pick<EditorCore, 'tree' | 'path'>>,
  selection: readonly number[],
  boardId: number,
): CreationTarget {
  if (selection.length === 1 && typeof core.tree === 'function' && typeof core.path === 'function') {
    const node = findNode(core.tree(), selection[0]);
    if (node?.type === 'Group') {
      const world = core.path(node.id).world;
      const inv = world ? invert(world) : null;
      if (inv) {
        return { parentId: node.id, toLocal: (pt) => mapPoint(inv, pt) };
      }
    }
  }
  return { parentId: boardId, toLocal: (pt) => pt };
}
