import { useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from 'react';
import type { TreeNode } from '../core/types';
import { dropTarget, lastRow, rows, zoneAt, type Zone } from './layers';

export type PlaceTarget = { parentId: number; index?: number };

interface Props {
  tree: TreeNode | null;
  selection: number[];
  onSelect(ids: number[]): void;
  onRename(id: number, name: string): void;
  onPlace(ids: number[], target: PlaceTarget): void;
}

/**
 * Layer tree, top first. Click selects a row; shift- or mod-click toggles it. Double-click renames.
 * Rows drag to reorder or reparent (a selected row drags the whole selection); chevrons collapse.
 */
export function LayersPanel({ tree, selection, onSelect, onRename, onPlace }: Props) {
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
  const [renaming, setRenaming] = useState<number | null>(null);
  const [drop, setDrop] = useState<{ id: number; zone: Zone } | null>(null);
  const dragged = useRef<number[]>([]);

  const click = (id: number, e: MouseEvent) => {
    if (!(e.shiftKey || e.metaKey || e.ctrlKey)) return onSelect([id]);
    onSelect(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
  };
  const toggle = (id: number, e: MouseEvent) => {
    e.stopPropagation(); // not a row click
    setCollapsed((c) => {
      const next = new Set(c);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };
  // Enter and Esc end through blur, so blur is the single commit point; Esc first restores the old name.
  const renameKey = (name: string, e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = name;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
  };
  const rename = (node: TreeNode, value: string) => {
    setRenaming(null);
    const name = value.trim();
    if (name !== '' && name !== node.name) onRename(node.id, name);
  };
  // The zone and `place` target under the pointer; the artboard row is all "into".
  const target = (node: TreeNode, root: boolean, e: DragEvent) => {
    if (!tree || dragged.current.length === 0) return null; // not a row drag (e.g. a file from the desktop)
    const r = e.currentTarget.getBoundingClientRect();
    const zone = root ? 'into' : zoneAt(e.clientY - r.top, r.height, node.type === 'Group');
    const t = dropTarget(tree, dragged.current, node.id, zone);
    return t && { zone, t };
  };
  const dragOver = (node: TreeNode, root: boolean, e: DragEvent) => {
    const d = target(node, root, e);
    if (d) e.preventDefault(); // allows the drop
    // "Below" an expanded group lands under its whole subtree: draw the line under its last visible row.
    const id = d?.zone === 'below' ? lastRow(node, collapsed) : node.id;
    setDrop((prev) => (d ? (prev?.id === id && prev.zone === d.zone ? prev : { id, zone: d.zone }) : null));
  };
  const dropOn = (node: TreeNode, root: boolean, e: DragEvent) => {
    const d = target(node, root, e);
    setDrop(null);
    if (!d) return;
    e.preventDefault();
    onPlace(dragged.current, d.t);
  };

  return (
    <div
      role="tree"
      className="layer-tree"
      onDragLeave={(e) => e.currentTarget.contains(e.relatedTarget as Node | null) || setDrop(null)}
    >
      {rows(tree, collapsed).map(({ node, depth }) => (
        <div
          key={node.id}
          role="treeitem"
          aria-selected={selection.includes(node.id)}
          aria-expanded={node.children.length > 0 ? !collapsed.has(node.id) : undefined}
          className={drop?.id === node.id ? `layer drop-${drop.zone}` : 'layer'}
          style={{ paddingLeft: 4 + depth * 12 }}
          draggable={depth > 0 && renaming !== node.id}
          onClick={(e) => click(node.id, e)}
          onDoubleClick={() => setRenaming(node.id)}
          onDragStart={(e) => {
            dragged.current = selection.includes(node.id) ? selection : [node.id];
            e.dataTransfer.setData('text/plain', String(node.id));
            e.dataTransfer.effectAllowed = 'move';
          }}
          onDragOver={(e) => dragOver(node, depth === 0, e)}
          onDrop={(e) => dropOn(node, depth === 0, e)}
          onDragEnd={() => {
            dragged.current = [];
            setDrop(null);
          }}
        >
          {node.children.length > 0
            ? <button className={collapsed.has(node.id) ? 'chevron closed' : 'chevron'} aria-label={collapsed.has(node.id) ? 'Expand' : 'Collapse'} onClick={(e) => toggle(node.id, e)} onDoubleClick={(e) => e.stopPropagation()} />
            : <span className="chevron" />}
          {renaming === node.id
            ? (
              <input
                defaultValue={node.name}
                autoFocus
                onFocus={(e) => e.currentTarget.select()}
                onKeyDown={(e) => renameKey(node.name, e)}
                onBlur={(e) => rename(node, e.currentTarget.value)}
                onClick={(e) => e.stopPropagation()} // not a row click
              />
            )
            : node.name || node.type}
        </div>
      ))}
    </div>
  );
}
