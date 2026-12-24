import type { EditorCore } from '../core/editor-core';
import type { PlaceTarget } from '../panels/LayersPanel';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import type { Edit } from './edit';
import { pruneSelection, topmost } from './selection';

type Core = Pick<EditorCore, 'tree' | 'props' | 'apply'>;

/** What the layers panel, its context menu and the command palette do to layers: one undo step each. */
export function layerActions(core: Core, ui: Store<UiState>, edit: Edit) {
  const onTop = (run: (top: number[]) => void) => (ids: number[]) => edit(() => {
    const top = topmost(core.tree(), ids);
    if (top.length > 0) run(top);
  });
  return {
    onSelect: (ids: number[]) => {
      const root = core.tree()?.id;
      ui.set({ selection: ids.filter((id) => id !== root), graphSel: null });
    },
    onRename: (id: number, value: string) => edit(() => core.apply([{ op: 'set', id, key: 'name', value }])),
    onPlace: (ids: number[], target: PlaceTarget) => edit(() => core.apply([{ op: 'place', ids, ...target }])),
    onMask: (id: number, masked: boolean) => edit(() => core.apply(masked
      ? [{ op: 'set', id, key: 'maskMode', value: 'alpha' }]
      : [{ op: 'unset', id, key: 'maskMode' }, { op: 'unset', id, key: 'invert' }])),
    /** Hiding sets the opacity to 0. The value it had stays in the UI state and the saved file, for showing it again. */
    onToggleHidden: (id: number, hidden: boolean) => edit(() => {
      const kept = ui.get().hiddenOpacity ?? {};
      if (!hidden) {
        core.apply([{ op: 'set', id, key: 'opacity', value: kept[id] ?? 1 }]);
        return;
      }
      const current = core.props([id]).opacity?.value;
      core.apply([{ op: 'set', id, key: 'opacity', value: 0 }]);
      if (typeof current === 'number' && current > 0) ui.set({ hiddenOpacity: { ...kept, [id]: current } });
    }),
    onToggleLock: (id: number, lock: boolean) => {
      const rest = (ui.get().locked ?? []).filter((x) => x !== id);
      ui.set({ locked: lock ? [...rest, id] : rest });
    },
    onDuplicate: onTop((top) => ui.set({ selection: core.apply([{ op: 'duplicate', ids: top }]) })),
    onDelete: onTop((top) => {
      core.apply(top.map((id) => ({ op: 'delete' as const, id })));
      pruneSelection(ui, core);
    }),
    onGroup: onTop((top) => ui.set({ selection: core.apply([{ op: 'group', ids: top }]) })),
    onUngroup: onTop((top) => {
      core.apply([{ op: 'ungroup', ids: top }]);
      pruneSelection(ui, core);
    }),
  };
}
