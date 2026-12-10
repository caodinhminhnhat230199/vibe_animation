import type { MouseEvent } from 'react';
import type { TreeNode } from '../core/types';

/** Depth-first rows, each level's children top first (reverse file order, as Figma). */
function rows(tree: TreeNode | null): { node: TreeNode; depth: number }[] {
  const out: { node: TreeNode; depth: number }[] = [];
  const walk = (node: TreeNode, depth: number) => {
    out.push({ node, depth });
    for (let i = node.children.length - 1; i >= 0; i--) walk(node.children[i], depth + 1);
  };
  if (tree) walk(tree, 0);
  return out;
}

/** Fully expanded, read-only tree. Click selects a row; shift- or mod-click toggles it. */
export function LayersPanel({ tree, selection, onSelect }: { tree: TreeNode | null; selection: number[]; onSelect(ids: number[]): void }) {
  const click = (id: number, e: MouseEvent) => {
    if (!(e.shiftKey || e.metaKey || e.ctrlKey)) return onSelect([id]);
    onSelect(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
  };
  return (
    <div role="tree" className="layer-tree">
      {rows(tree).map(({ node, depth }) => (
        <div
          key={node.id}
          role="treeitem"
          aria-selected={selection.includes(node.id)}
          className="layer"
          style={{ paddingLeft: 8 + depth * 12 }}
          onClick={(e) => click(node.id, e)}
        >
          {node.name || node.type}
        </div>
      ))}
    </div>
  );
}
