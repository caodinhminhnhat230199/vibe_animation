import type { EditorCore } from '../core/editor-core';
import { pause } from './animate';
import { commitOpen, type LiveEdit } from '../core/live';
import { EditorError, type AnimationInfo, type Command, type TreeNode } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { topmost } from './selection';

/** `own`: the LiveEdit that `run` drives, which stays open. */
export type Edit = (run: () => void, own?: LiveEdit) => void;

/**
 * The single path for document changes that come from the UI outside the canvas tools (panels, toolbar, shortcuts).
 * It finishes the active tool's session and commits every other open LiveEdit first, because an open transaction
 * would otherwise absorb the change or roll it back. A rejected command goes to the status line; any other error is
 * rethrown. Playback pauses first (`anims`: the document's animations, for the duration clamp), so no edit keys a
 * moving playhead.
 */
export function makeEdit(ui: Store<UiState>, finish: () => void, anims?: () => AnimationInfo[]): Edit {
  return (run, own) => {
    if (ui.get().preview) {
      ui.set({ status: 'Leave Preview to edit' });
      return;
    }
    pause(ui, anims);
    finish();
    commitOpen(own);
    try {
      run();
    } catch (e) {
      if (!(e instanceof EditorError)) throw e;
      ui.set({ status: e.message }); // the batch was atomic: the document is untouched
    }
  };
}

/** The node `id` in `tree`, or null. */
function find(tree: TreeNode | null, id: number): TreeNode | null {
  if (!tree) return null;
  if (tree.id === id) return tree;
  for (const c of tree.children) {
    const hit = find(c, id);
    if (hit) return hit;
  }
  return null;
}

/**
 * Group, ungroup, duplicate and delete (Call 23). Each acts on the selection without ids nested under other selected
 * ids, is a no-op on an empty selection, and leaves its result selected.
 */
export function structuralActions(core: Pick<EditorCore, 'tree' | 'apply'>, ui: Store<UiState>, edit: Edit) {
  // The selection is read inside `edit`: a finished pen session may just have selected its path.
  const on = (f: (ids: number[], tree: TreeNode | null) => number[]) => () => edit(() => {
    const tree = core.tree();
    const ids = topmost(tree, ui.get().selection);
    if (ids.length > 0) ui.set({ selection: f(ids, tree) });
  });
  return {
    group: on((ids) => core.apply([{ op: 'group', ids }])),
    ungroup: on((ids, tree) => {
      // The groups' children (read before they move) replace the groups; other ids stay selected.
      const next = ids.flatMap((id) => {
        const n = find(tree, id);
        return n?.type === 'Group' ? n.children.map((c) => c.id) : [id];
      });
      core.apply([{ op: 'ungroup', ids }]);
      return next;
    }),
    duplicate: on((ids) => core.apply([{
      op: 'duplicate',
      ids,
      ...(ui.get().mode === 'animate' && { preserveKeyframes: true }),
    }])),
    delete: on((ids) => {
      core.apply(ids.map((id): Command => ({ op: 'delete', id })));
      return [];
    }),
  };
}
