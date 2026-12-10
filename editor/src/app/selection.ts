import type { EditorCore } from '../core/editor-core';
import { treeIds } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

/** Drops selected ids the document no longer has (after undo/redo/open), before the next query sees them. */
export function pruneSelection(ui: Store<UiState>, core: Pick<EditorCore, 'tree'>): void {
  const ids = treeIds(core.tree());
  const selection = ui.get().selection;
  const kept = selection.filter((id) => ids.has(id));
  if (kept.length !== selection.length) ui.set({ selection: kept });
}
