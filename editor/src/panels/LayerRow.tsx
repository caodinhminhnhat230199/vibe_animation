import { memo, type DragEvent, type KeyboardEvent, type MouseEvent } from 'react';
import type { TreeNode } from '../core/types';
import type { Zone } from './layers';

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

/** The panel's handlers, by node id. One object for the panel's lifetime, so an unchanged row skips its render. */
export interface RowHandlers {
  click(id: number, e: MouseEvent): void;
  toggle(id: number, e: MouseEvent): void;
  startRename(id: number): void;
  rename(id: number, value: string): void;
  contextMenu(id: number, e: MouseEvent): void;
  dragStart(id: number, e: DragEvent): void;
  dragOver(id: number, e: DragEvent): void;
  drop(id: number, e: DragEvent): void;
  dragEnd(): void;
  lock(id: number, locked: boolean): void;
  hide(id: number, hidden: boolean): void;
}

interface RowProps {
  id: number;
  name: string;
  type: string;
  mask: TreeNode['mask'];
  depth: number;
  hasChildren: boolean;
  collapsed: boolean;
  selected: boolean;
  hidden: boolean;
  locked: boolean;
  renaming: boolean;
  drop: Zone | null;
  canLock: boolean;
  canHide: boolean;
  on: RowHandlers;
}

/** One layer row. Memoized with plain props: a document edit re-renders only the rows it changed. */
export const LayerRow = memo(function LayerRow({
  id, name, type, mask, depth, hasChildren, collapsed, selected, hidden, locked, renaming, drop, canLock, canHide, on,
}: RowProps) {
  const cls = ['layer', drop ? `drop-${drop}` : '', hidden ? 'is-hidden' : '', locked ? 'is-locked' : ''].filter(Boolean).join(' ');
  const renameKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = name;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
  };
  return (
    <div
      role="treeitem"
      aria-selected={selected}
      aria-expanded={hasChildren ? !collapsed : undefined}
      className={cls}
      style={{ paddingLeft: 4 + depth * 12 }}
      draggable={depth > 0 && !renaming && !locked}
      onClick={(e) => on.click(id, e)}
      onDoubleClick={() => on.startRename(id)}
      onContextMenu={(e) => on.contextMenu(id, e)}
      onDragStart={(e) => on.dragStart(id, e)}
      onDragOver={(e) => on.dragOver(id, e)}
      onDrop={(e) => on.drop(id, e)}
      onDragEnd={() => on.dragEnd()}
    >
      {hasChildren
        ? (
          <button
            type="button"
            className={collapsed ? 'chevron closed' : 'chevron'}
            aria-label={collapsed ? 'Expand' : 'Collapse'}
            onClick={(e) => on.toggle(id, e)}
            onDoubleClick={(e) => e.stopPropagation()}
          />
        )
        : <span className="chevron" />}
      <LayerTypeIcon type={type} />
      {renaming
        ? (
          <input
            defaultValue={name}
            autoFocus
            onFocus={(e) => e.currentTarget.select()}
            onKeyDown={renameKey}
            onBlur={(e) => on.rename(id, e.currentTarget.value)}
            onClick={(e) => e.stopPropagation()}
          />
        )
        : (
          <>
            <span className="layer-name">{name || type}</span>
            {mask && (
              <span className="layer-mask" aria-label={MASK_LABEL[mask]} title={MASK_LABEL[mask]}>
                {mask === 'luminance' ? 'L' : 'M'}
              </span>
            )}
            {depth > 0 && (
              <span className="layer-actions" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
                {canLock && (
                  <button
                    type="button"
                    className={locked ? 'layer-act active' : 'layer-act'}
                    aria-label={locked ? 'Unlock layer' : 'Lock layer'}
                    aria-pressed={locked}
                    title={locked ? 'Unlock layer' : 'Lock layer'}
                    onClick={() => on.lock(id, !locked)}
                  >
                    <LockIcon locked={locked} />
                  </button>
                )}
                {canHide && (
                  <button
                    type="button"
                    className={hidden ? 'layer-act active' : 'layer-act'}
                    aria-label={hidden ? 'Show layer' : 'Hide layer'}
                    aria-pressed={hidden}
                    title={hidden ? 'Show layer' : 'Hide layer'}
                    onClick={() => on.hide(id, !hidden)}
                  >
                    <EyeIcon hidden={hidden} />
                  </button>
                )}
              </span>
            )}
          </>
        )}
    </div>
  );
});
