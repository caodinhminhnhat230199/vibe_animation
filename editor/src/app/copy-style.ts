import type { EditorCore } from '../core/editor-core';
import { treeIds, type Command, type NewObject, type NodeEffectType } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import type { Edit } from './edit';

const EFFECTS: ReadonlySet<NodeEffectType> = new Set(['DropShadow', 'InnerShadow', 'LayerBlur', 'OuterGlow', 'BackgroundBlur']);

/** `paints`: the fills and strokes in stacking order; undefined when the layer has none to give (a group, an image). */
interface Style { paints?: NewObject[]; effects: NewObject[] }

let copied: Style | null = null; // shared by all project tabs

/** `o` without the ids of the copied layer. */
const fresh = ({ type, props, children }: NewObject): NewObject =>
  ({ type, ...(props && { props }), ...(children && { children: children.map(fresh) }) });

type Core = Pick<EditorCore, 'tree' | 'copy' | 'props' | 'shape' | 'text' | 'effects' | 'apply'>;

function readStyle(core: Core, id: number): Style {
  const [layer] = core.copy([id]).objects;
  const parts = layer.children ?? [];
  const effects = parts.filter((o) => (EFFECTS as ReadonlySet<unknown>).has(o.type)).map(fresh);
  if (layer.type === 'Shape') return { paints: parts.filter((o) => o.type === 'Fill' || o.type === 'Stroke').map(fresh), effects };
  const color = layer.type === 'Text' ? core.text(id).runs[0]?.color : undefined;
  return { effects, ...(color && { paints: [{ type: 'Fill', children: [{ type: 'SolidColor', props: { color } }] }] }) };
}

/** Replaces the fills, strokes and effects of `id`. A text takes the first solid fill as its color. */
function styleCommands(core: Core, id: number, type: string, { paints, effects }: Style): Command[] {
  const remove = (ids: { id: number }[]): Command[] => ids.map((o) => ({ op: 'delete', id: o.id }));
  const add = (objects: NewObject[]): Command[] => objects.map((o) => ({ op: 'create', object: { ...o, parentId: id } }));
  if (type === 'ComponentInstance') return []; // it takes no effects of its own
  const cmds = [...remove(core.effects(id)), ...add(effects)];
  if (paints && type === 'Shape') {
    const { fills, strokes } = core.shape(id);
    cmds.push(...remove([...fills, ...strokes]), ...add(paints));
  }
  const color = paints?.find((o) => o.type === 'Fill')?.children?.find((o) => o.type === 'SolidColor')?.props?.color;
  if (color !== undefined && type === 'Text') {
    cmds.push(...core.text(id).runs.map((run): Command => ({ op: 'set', id: run.id, key: 'color', value: color })));
  }
  return cmds;
}

/** Copies the look of the first selected layer and gives it to every selected layer in one undo step. */
export function styleActions(core: Core, ui: Store<UiState>, edit: Edit) {
  const selected = () => {
    const ids = treeIds(core.tree());
    return ui.get().selection.filter((id) => ids.has(id));
  };
  return {
    copyStyle: () => {
      const [id] = selected();
      if (id === undefined || ui.get().preview) return;
      copied = readStyle(core, id);
      ui.set({ status: 'Style copied' });
    },
    pasteStyle: () => edit(() => {
      const style = copied;
      const ids = selected();
      if (!style || ids.length === 0) return ui.set({ status: style ? 'Select a layer to paste the style on' : 'Copy a style first' });
      const types = new Map<number, string>();
      const walk = (n: { id: number; type: string; children: typeof n[] }) => { types.set(n.id, n.type); n.children.forEach(walk); };
      const tree = core.tree();
      if (tree) walk(tree);
      core.apply(ids.flatMap((id) => styleCommands(core, id, types.get(id) ?? '', style)));
    }),
  };
}
