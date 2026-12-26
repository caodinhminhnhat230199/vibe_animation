import type { EditorCore } from '../core/editor-core';
import type { Command, TreeNode } from '../core/types';
import { flipCommands, type FlipAxis } from '../panels/align';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import type { Edit } from './edit';
import { topmost } from './selection';

/** Every node that has a selected child, in tree order, with its children bottom first. */
function parentsOf(tree: TreeNode | null, ids: ReadonlySet<number>): TreeNode[] {
  const out: TreeNode[] = [];
  const walk = (n: TreeNode) => {
    if (n.children.some((c) => ids.has(c.id))) out.push(n);
    n.children.forEach(walk);
  };
  if (tree) walk(tree);
  return out;
}

/** Moves each selected child one slot up (`step` 1) or down (-1); those already against the end stay. */
function stepCommands(parent: TreeNode, ids: ReadonlySet<number>, step: 1 | -1): Command[] {
  const order = parent.children.map((c) => c.id);
  const cmds: Command[] = [];
  // From the end they move towards, so a run of selected layers moves as one.
  for (const id of step === 1 ? [...order].reverse() : [...order]) {
    const to = order.indexOf(id) + step;
    if (!ids.has(id) || to < 0 || to >= order.length || ids.has(order[to])) continue;
    order.splice(to - step, 1);
    order.splice(to, 0, id);
    cmds.push({ op: 'place', ids: [id], parentId: parent.id, index: to });
  }
  return cmds;
}

/** Select all, stacking order and flip on the selection. Order and flip are one undo step each, none when nothing changes. */
export function arrangeActions(core: Pick<EditorCore, 'tree' | 'bounds' | 'apply'>, ui: Store<UiState>, edit: Edit) {
  // The selection is read inside `edit`: a finished pen session may just have selected its path.
  const on = (build: (ids: number[], tree: TreeNode | null) => Command[]) => () => edit(() => {
    const tree = core.tree();
    const ids = topmost(tree, ui.get().selection);
    const cmds = ids.length > 0 ? build(ids, tree) : [];
    if (cmds.length > 0) core.apply(cmds);
  });
  const reorder = (build: (parent: TreeNode, ids: ReadonlySet<number>) => Command[]) => on((ids, tree) => {
    const set = new Set(ids);
    return parentsOf(tree, set).flatMap((parent) => build(parent, set));
  });
  const all = (index?: number) => reorder((parent, ids) => [{
    op: 'place', ids: parent.children.filter((c) => ids.has(c.id)).map((c) => c.id), parentId: parent.id,
    ...(index !== undefined && { index }),
  }]);
  const flip = (axis: FlipAxis) => on((ids) => flipCommands(core.bounds(ids), ids, axis));
  return {
    /** The layers beside the selection, or the artboard's; locked and hidden ones are left out. */
    selectAll: () => { // no document change, so not through `edit`, which would drop an open agent draft
      const tree = core.tree();
      const { selection, locked = [], preview } = ui.get();
      if (preview) return;
      const parents = parentsOf(tree, new Set(selection));
      const parent = parents.length === 1 ? parents[0] : tree;
      if (parent) ui.set({ selection: parent.children.filter((c) => !c.hidden && !locked.includes(c.id)).map((c) => c.id), graphSel: null });
    },
    bringToFront: all(),
    sendToBack: all(0),
    bringForward: reorder((parent, ids) => stepCommands(parent, ids, 1)),
    sendBackward: reorder((parent, ids) => stepCommands(parent, ids, -1)),
    flipHorizontal: flip('x'),
    flipVertical: flip('y'),
  };
}
