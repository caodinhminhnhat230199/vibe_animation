import { useEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent, type MouseEvent } from 'react';
import type { TreeNode } from '../core/types';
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

const MASK_LABEL = { alpha: 'Alpha mask', luminance: 'Luminance mask' } as const;

function LayerTypeIcon({ type }: { type: string }) {
  const common = { width: 12, height: 12, viewBox: '0 0 12 12', fill: 'none', stroke: 'currentColor', strokeWidth: 1.25, 'aria-hidden': true as const, className: 'layer-icon' };
  switch (type) {
    case 'Artboard':
      return <svg {...common}><rect x="2" y="2" width="8" height="8" rx="1" /><path d="M4 0.8V2M8 0.8V2M0.8 4H2M0.8 8H2" /></svg>;
    case 'Group':
      return <svg {...common}><path d="M1.5 3.5h3l1 1.2h5v4.8h-9z" /></svg>;
    case 'Text':
      return <svg {...common}><path d="M2.2 2.5h7.6M6 2.5v7M4.2 9.5h3.6" /></svg>;
    case 'Bone':
      return <svg {...common}><circle cx="3" cy="9" r="1.4" /><path d="M4 8l5.5-5.5L8 10z" /></svg>;
    case 'Image':
      return <svg {...common}><rect x="1.5" y="2" width="9" height="8" rx="1" /><circle cx="4.2" cy="4.8" r="0.9" fill="currentColor" stroke="none" /><path d="M2 8.8l2.5-2.5 1.8 1.6 1.7-1.9 2 2.8" /></svg>;
    default: // Shape
      return <svg {...common}><path d="M6 1.5l4.2 3.2-1.6 5.3H3.4L1.8 4.7z" /></svg>;
  }
}

function EyeIcon({ hidden }: { hidden: boolean }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.2" aria-hidden="true">
      <path d="M1.2 6c1.1-2.2 2.9-3.3 4.8-3.3S9.7 3.8 10.8 6c-1.1 2.2-2.9 3.3-4.8 3.3S2.3 8.2 1.2 6z" />
      <circle cx="6" cy="6" r="1.5" />
      {hidden && <path d="M2 10L10 2" />}
    </svg>
  );
}

function LockIcon({ locked }: { locked: boolean }) {
  return (
    <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.2" aria-hidden="true">
      <rect x="2.5" y="5.5" width="7" height="5" rx="1" />
      {locked
        ? <path d="M4 5.5V3.8a2 2 0 1 1 4 0v1.7" />
        : <path d="M4 5.5V3.8a2 2 0 0 1 3.6-1.2" />}
    </svg>
  );
}

/**
 * Layer tree, top first. Click selects a row; shift-click selects a contiguous range;
 * mod-click toggles a row. Double-click renames. Search filters preserving ancestors.
 * Right-click opens a full layer context menu; rows drag to reorder or reparent.
 */
export function LayersPanel({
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

  const renameKey = (name: string, e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = name;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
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
        {visibleRows.map(({ node, depth }) => {
          const isHidden = Boolean(node.hidden);
          const isLocked = lockedSet.has(node.id);
          const cls = [
            'layer',
            drop?.id === node.id ? `drop-${drop.zone}` : '',
            isHidden ? 'is-hidden' : '',
            isLocked ? 'is-locked' : '',
          ].filter(Boolean).join(' ');
          return (
            <div
              key={node.id}
              role="treeitem"
              aria-selected={selection.includes(node.id)}
              aria-expanded={node.children.length > 0 ? !collapsed.has(node.id) : undefined}
              className={cls}
              style={{ paddingLeft: 4 + depth * 12 }}
              draggable={depth > 0 && renaming !== node.id && !isLocked}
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
                ? (
                  <button
                    type="button"
                    className={collapsed.has(node.id) ? 'chevron closed' : 'chevron'}
                    aria-label={collapsed.has(node.id) ? 'Expand' : 'Collapse'}
                    onClick={(e) => toggle(node.id, e)}
                    onDoubleClick={(e) => e.stopPropagation()}
                  />
                )
                : <span className="chevron" />}
              <LayerTypeIcon type={node.type} />
              {renaming === node.id
                ? (
                  <input
                    defaultValue={node.name}
                    autoFocus
                    onFocus={(e) => e.currentTarget.select()}
                    onKeyDown={(e) => renameKey(node.name, e)}
                    onBlur={(e) => rename(node, e.currentTarget.value)}
                    onClick={(e) => e.stopPropagation()}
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
                    {depth > 0 && (
                      <span className="layer-actions" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
                        {onToggleLock && (
                          <button
                            type="button"
                            className={isLocked ? 'layer-act active' : 'layer-act'}
                            aria-label={isLocked ? 'Unlock layer' : 'Lock layer'}
                            aria-pressed={isLocked}
                            title={isLocked ? 'Unlock layer' : 'Lock layer'}
                            onClick={() => onToggleLock(node.id, !isLocked)}
                          >
                            <LockIcon locked={isLocked} />
                          </button>
                        )}
                        {onToggleHidden && (
                          <button
                            type="button"
                            className={isHidden ? 'layer-act active' : 'layer-act'}
                            aria-label={isHidden ? 'Show layer' : 'Hide layer'}
                            aria-pressed={isHidden}
                            title={isHidden ? 'Show layer' : 'Hide layer'}
                            onClick={() => onToggleHidden(node.id, !isHidden)}
                          >
                            <EyeIcon hidden={isHidden} />
                          </button>
                        )}
                      </span>
                    )}
                  </>
                )}
            </div>
          );
        })}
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
}
