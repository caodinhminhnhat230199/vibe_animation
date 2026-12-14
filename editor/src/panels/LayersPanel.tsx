import { useEffect, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from 'react';
import type { TreeNode } from '../core/types';
import { dropTarget, lastRow, rows, zoneAt, type Zone } from './layers';

export type PlaceTarget = { parentId: number; index?: number };

interface Props {
  tree: TreeNode | null;
  selection: number[];
  onSelect(ids: number[]): void;
  onRename(id: number, name: string): void;
  onPlace(ids: number[], target: PlaceTarget): void;
  onMask?: (id: number, masked: boolean) => void;
}

type LayerMenu = { id: number; masked: boolean; left: number; top: number };

const MASK_LABEL = { alpha: 'Alpha mask', luminance: 'Luminance mask' } as const;

/**
 * Layer tree, top first. Click selects a row; shift- or mod-click toggles it. Double-click renames.
 * Right-click on a Shape toggles mask mode via context menu. Rows drag to reorder or reparent; chevrons collapse.
 */
export function LayersPanel({ tree, selection, onSelect, onRename, onPlace, onMask }: Props) {
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
  const [renaming, setRenaming] = useState<number | null>(null);
  const [drop, setDrop] = useState<{ id: number; zone: Zone } | null>(null);
  const [menu, setMenu] = useState<LayerMenu | null>(null);
  const dragged = useRef<number[]>([]);
  const menuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!menu) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        setMenu(null);
      }
    };
    const onPointerDown = (e: globalThis.PointerEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node | null)) setMenu(null);
    };
    const dismiss = () => setMenu(null);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('blur', dismiss);
    window.addEventListener('scroll', dismiss, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('blur', dismiss);
      window.removeEventListener('scroll', dismiss, true);
    };
  }, [menu]);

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

  const contextMenu = (node: TreeNode, depth: number, e: MouseEvent) => {
    if (depth === 0 || node.type !== 'Shape') {
      setMenu(null);
      return;
    }
    e.preventDefault();
    const left = Math.max(0, Math.min(e.clientX, window.innerWidth - 160));
    const top = Math.max(0, Math.min(e.clientY, window.innerHeight - 40));
    setMenu({ id: node.id, masked: Boolean(node.mask), left, top });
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
          onContextMenu={(e) => contextMenu(node, depth, e)}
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
            : (
              <>
                <span className="layer-name">{node.name || node.type}</span>
                {node.mask && (
                  <span
                    className="layer-mask"
                    aria-label={MASK_LABEL[node.mask]}
                    title={MASK_LABEL[node.mask]}
                  >
                    {node.mask === 'luminance' ? 'L' : 'M'}
                  </span>
                )}
              </>
            )}
        </div>
      ))}
      {menu && (
        <div
          ref={menuRef}
          role="menu"
          aria-label="Layer menu"
          className="layer-menu"
          style={{ left: menu.left, top: menu.top }}
        >
          <button
            type="button"
            role="menuitem"
            onClick={() => {
              onMask?.(menu.id, !menu.masked);
              setMenu(null);
            }}
          >
            {menu.masked ? 'Stop using as mask' : 'Use as mask'}
          </button>
        </div>
      )}
    </div>
  );
}
