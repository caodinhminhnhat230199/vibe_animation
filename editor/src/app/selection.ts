import type { EditorCore } from '../core/editor-core';
import { treeIds } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

/** Drops selected ids the document no longer has (after undo/redo/open), before the next query sees them; leaves path edit mode on a lost Shape. */
export function pruneSelection(ui: Store<UiState>, core: Pick<EditorCore, 'tree'>): void {
  const ids = treeIds(core.tree());
  const { selection, editing } = ui.get();
  const kept = selection.filter((id) => ids.has(id));
  const lost = editing !== null && !ids.has(editing);
  if (kept.length !== selection.length || lost) ui.set({ selection: kept, ...(lost && { editing: null }) });
}
