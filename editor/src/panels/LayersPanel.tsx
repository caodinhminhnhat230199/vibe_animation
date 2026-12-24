import { memo, useEffect, useMemo, useRef, useState, type DragEvent, type MouseEvent } from 'react';
import type { TreeNode } from '../core/types';
import { LayerRow, type RowHandlers } from './LayerRow';
import { collectCollapsible, dropTarget, filterRows, lastRow, selectRange, zoneAt, type Zone } from './layers';

export type PlaceTarget = { parentId: number; index?: number };

interface Props {
  tree: TreeNode | null;
  selection: number[];
  locked?: number[];
  onSelect(ids: number[]): void;
  onRename(id: number, name: string): void;
  onPlace(ids: number[], target: PlaceTarget): void;
  onMask?: (id: number, masked: boolean) => void;
  onToggleHidden?: (id: number, hidden: boolean) => void;
  onToggleLock?: (id: number, locked: boolean) => void;
  onDuplicate?: (ids: number[]) => void;
  onDelete?: (ids: number[]) => void;
  onGroup?: (ids: number[]) => void;
  onUngroup?: (ids: number[]) => void;
}

type LayerMenu = { node: TreeNode; depth: number; left: number; top: number };

/**
 * Layer tree, top first. Click selects a row; shift-click selects a contiguous range;
 * mod-click toggles a row. Double-click renames. Search filters preserving ancestors.
 * Right-click opens a full layer context menu; rows drag to reorder or reparent.
 */
export const LayersPanel = memo(function LayersPanel({
  tree,
  selection,
  locked = [],
  onSelect,
  onRename,
  onPlace,
  onMask,
  onToggleHidden,
  onToggleLock,
  onDuplicate,
  onDelete,
  onGroup,
  onUngroup,
}: Props) {
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
  const [renaming, setRenaming] = useState<number | null>(null);
  const [drop, setDrop] = useState<{ id: number; zone: Zone } | null>(null);
  const [menu, setMenu] = useState<LayerMenu | null>(null);
  const [filter, setFilter] = useState('');
  const dragged = useRef<number[]>([]);
  const menuRef = useRef<HTMLDivElement | null>(null);

  const selected = useMemo(() => new Set(selection), [selection]);
  const lockedSet = useMemo(() => new Set(locked), [locked]);
  const visibleRows = useMemo(() => filterRows(tree, collapsed, filter), [tree, collapsed, filter]);
  const visibleIds = useMemo(() => visibleRows.map((r) => r.node.id), [visibleRows]);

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
    if (e.shiftKey && selection.length > 0) {
      const anchor = selection[selection.length - 1];
      const range = selectRange(visibleIds, anchor, id).filter((nid) => nid !== tree?.id);
      return onSelect(range.length > 0 ? range : [id]);
    }
    if (e.metaKey || e.ctrlKey) {
      return onSelect(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
    }
    return onSelect([id]);
  };

  const toggle = (id: number, e: MouseEvent) => {
    e.stopPropagation(); // not a row click
    setCollapsed((c) => {
      const next = new Set(c);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  };

  const rename = (node: TreeNode, value: string) => {
    setRenaming(null);
    const name = value.trim();
    if (name !== '' && name !== node.name) onRename(node.id, name);
  };

  const target = (node: TreeNode, root: boolean, e: DragEvent) => {
    if (!tree || dragged.current.length === 0) return null;
    const r = e.currentTarget.getBoundingClientRect();
    const zone = root ? 'into' : zoneAt(e.clientY - r.top, r.height, node.type === 'Group');
    const t = dropTarget(tree, dragged.current, node.id, zone);
    return t && { zone, t };
  };

  const dragOver = (node: TreeNode, root: boolean, e: DragEvent) => {
    const d = target(node, root, e);
    if (d) e.preventDefault();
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
    e.preventDefault();
    const left = Math.max(0, Math.min(e.clientX, window.innerWidth - 170));
    const top = Math.max(0, Math.min(e.clientY, window.innerHeight - 220));
    setMenu({ node, depth, left, top });
  };

  const rowById = useMemo(() => new Map(visibleRows.map((r) => [r.node.id, r])), [visibleRows]);
  const withRow = (id: number, f: (node: TreeNode, depth: number) => void) => {
    const r = rowById.get(id);
    if (r) f(r.node, r.depth);
  };
  // The rows get one stable object that calls the latest render's handlers.
  const latest = useRef<RowHandlers>(null!);
  latest.current = {
    click,
    toggle,
    startRename: setRenaming,
    rename: (id, value) => withRow(id, (node) => rename(node, value)),
    contextMenu: (id, e) => withRow(id, (node, depth) => contextMenu(node, depth, e)),
    dragStart: (id, e) => {
      dragged.current = selection.includes(id) ? selection : [id];
      e.dataTransfer.setData('text/plain', String(id));
      e.dataTransfer.effectAllowed = 'move';
    },
    dragOver: (id, e) => withRow(id, (node, depth) => dragOver(node, depth === 0, e)),
    drop: (id, e) => withRow(id, (node, depth) => dropOn(node, depth === 0, e)),
    dragEnd: () => {
      dragged.current = [];
      setDrop(null);
    },
    lock: (id, value) => onToggleLock?.(id, value),
    hide: (id, value) => onToggleHidden?.(id, value),
  };
  const on = useMemo<RowHandlers>(() => ({
    click: (id, e) => latest.current.click(id, e),
    toggle: (id, e) => latest.current.toggle(id, e),
    startRename: (id) => latest.current.startRename(id),
    rename: (id, value) => latest.current.rename(id, value),
    contextMenu: (id, e) => latest.current.contextMenu(id, e),
    dragStart: (id, e) => latest.current.dragStart(id, e),
    dragOver: (id, e) => latest.current.dragOver(id, e),
    drop: (id, e) => latest.current.drop(id, e),
    dragEnd: () => latest.current.dragEnd(),
    lock: (id, value) => latest.current.lock(id, value),
    hide: (id, value) => latest.current.hide(id, value),
  }), []);

  const menuIds = (node: TreeNode) => (selection.includes(node.id) ? selection : [node.id]);

  return (
    <div className="layers-wrap">
      <div className="layers-search">
        <input
          type="search"
          aria-label="Filter layers"
          placeholder="Search layers…"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape' && filter) {
              e.stopPropagation();
              setFilter('');
            }
          }}
        />
        {filter && (
          <button
            type="button"
            className="layers-search-clear"
            aria-label="Clear filter"
            onClick={() => setFilter('')}
          >
            ×
          </button>
        )}
      </div>
      <div
        role="tree"
        className="layer-tree"
        onDragLeave={(e) => e.currentTarget.contains(e.relatedTarget as Node | null) || setDrop(null)}
      >
        {visibleRows.map(({ node, depth }) => (
          <LayerRow
            key={node.id}
            id={node.id}
            name={node.name}
            type={node.type}
            mask={node.mask}
            depth={depth}
            hasChildren={node.children.length > 0}
            collapsed={collapsed.has(node.id)}
            selected={selected.has(node.id)}
            hidden={Boolean(node.hidden)}
            locked={lockedSet.has(node.id)}
            renaming={renaming === node.id}
            drop={drop?.id === node.id ? drop.zone : null}
            canLock={onToggleLock !== undefined}
            canHide={onToggleHidden !== undefined}
            on={on}
          />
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
                setRenaming(menu.node.id);
                setMenu(null);
              }}
            >
              Rename
            </button>
            {menu.depth > 0 && onDuplicate && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDuplicate(menuIds(menu.node));
                  setMenu(null);
                }}
              >
                Duplicate
              </button>
            )}
            {menu.depth > 0 && onGroup && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onGroup(menuIds(menu.node));
                  setMenu(null);
                }}
              >
                Group
              </button>
            )}
            {menu.depth > 0 && menu.node.type === 'Group' && onUngroup && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onUngroup(menuIds(menu.node));
                  setMenu(null);
                }}
              >
                Ungroup
              </button>
            )}
            {menu.depth > 0 && onToggleHidden && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onToggleHidden(menu.node.id, !menu.node.hidden);
                  setMenu(null);
                }}
              >
                {menu.node.hidden ? 'Show' : 'Hide'}
              </button>
            )}
            {menu.depth > 0 && onToggleLock && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onToggleLock(menu.node.id, !lockedSet.has(menu.node.id));
                  setMenu(null);
                }}
              >
                {lockedSet.has(menu.node.id) ? 'Unlock' : 'Lock'}
              </button>
            )}
            {menu.depth > 0 && menu.node.type === 'Shape' && onMask && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onMask(menu.node.id, !menu.node.mask);
                  setMenu(null);
                }}
              >
                {menu.node.mask ? 'Stop using as mask' : 'Use as mask'}
              </button>
            )}
            {menu.depth > 0 && onDelete && (
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDelete(menuIds(menu.node));
                  setMenu(null);
                }}
              >
                Delete
              </button>
            )}
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                setCollapsed(collectCollapsible(tree));
                setMenu(null);
              }}
            >
              Collapse all
            </button>
          </div>
        )}
      </div>
    </div>
  );
});
