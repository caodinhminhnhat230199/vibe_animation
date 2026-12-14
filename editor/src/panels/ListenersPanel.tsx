import { useEffect, useMemo } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type {
  BoolChange, EventInfo, InputType, ListenerAction, ListenerEvent, StateMachineInfo, TreeNode,
} from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { NumberField } from './NumberField';
import { liveChange, Select } from './PaintSection';

const TARGET_TYPES = new Set(['Shape', 'Group', 'Image']);
const POINTERS: [ListenerEvent, string][] = [
  ['down', 'down'], ['up', 'up'], ['enter', 'enter'], ['exit', 'exit'], ['move', 'move'],
];
const CHANGES: [BoolChange, string][] = [
  ['setTrue', 'setTrue'], ['setFalse', 'setFalse'], ['toggle', 'toggle'],
];

function collectTargets(node: TreeNode | null, depth = 0, out: [string, string][] = []): [string, string][] {
  if (!node) return out;
  const hit = TARGET_TYPES.has(node.type);
  if (hit) out.push([String(node.id), `${'\u00A0\u00A0'.repeat(depth)}${node.name || `${node.type} #${node.id}`}`]);
  for (const c of node.children) collectTargets(c, hit ? depth + 1 : depth, out);
  return out;
}

export function ListenersPanel({ machine, tree, events, selection, edit, core, ui }: {
  machine: StateMachineInfo;
  tree: TreeNode | null;
  events: EventInfo[];
  selection: number[];
  edit: Edit;
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  ui: Store<UiState>;
}) {
  const live = useMemo(() => new LiveEdit(core), [core]);
  useEffect(() => () => live.commit(), [live]);
  const change = liveChange(edit, live);

  const targets = useMemo(() => collectTargets(tree), [tree]);
  const targetIds = useMemo(() => new Set(targets.map(([id]) => Number(id))), [targets]);

  const byKind = (kind: InputType) =>
    machine.inputs.filter((i) => i.type === kind).map((i): [string, string] => [String(i.id), i.name || `#${i.id}`]);
  const bools = byKind('bool');
  const nums = byKind('number');
  const trigs = byKind('trigger');
  const eventOpts = events.map((e): [string, string] => [String(e.id), e.name || `#${e.id}`]);

  const addListener = () => {
    const targetId = selection.find((id) => targetIds.has(id)) ?? targets[0]?.[0];
    if (targetId === undefined) {
      ui.set({ status: 'Add a shape first' });
      return;
    }
    edit(() => core.apply([{ op: 'addListener', stateMachineId: machine.id, targetId: Number(targetId) }]));
  };

  const addAction = (listenerId: number, kind: string) => {
    let action: ListenerAction | null = null;
    if (kind === 'setBool' && bools[0]) action = { type: 'setBool', inputId: Number(bools[0][0]), change: 'setTrue' };
    else if (kind === 'setNumber' && nums[0]) action = { type: 'setNumber', inputId: Number(nums[0][0]), value: 0 };
    else if (kind === 'fireTrigger' && trigs[0]) action = { type: 'fireTrigger', inputId: Number(trigs[0][0]) };
    else if (kind === 'fireEvent' && eventOpts[0]) action = { type: 'fireEvent', eventId: Number(eventOpts[0][0]) };
    if (action) edit(() => core.apply([{ op: 'addListenerAction', listenerId, action }]));
  };

  const setProp = (id: number, key: string, value: string | number) =>
    edit(() => core.apply([{ op: 'set', id, key, value }]));

  return (
    <div className="sm-listeners">
      <div className="sm-list-head">
        <span>Listeners</span>
        <button type="button" aria-label="Add listener" onClick={addListener}>+</button>
      </div>
      {machine.listeners.map((l, idx) => (
        <div key={l.id} role="group" aria-label={`Listener ${idx + 1}`} className="sm-card">
          <div className="sm-card-head">
            <Select
              label="Target"
              value={String(l.targetId)}
              options={targets}
              pick={(v) => setProp(l.id, 'targetId', Number(v))}
            />
            <Select
              label="Pointer"
              value={l.pointerEvent}
              options={POINTERS}
              pick={(v) => setProp(l.id, 'pointerEvent', v)}
            />
            <button
              type="button"
              aria-label={`Delete listener ${idx + 1}`}
              onClick={() => edit(() => core.apply([{ op: 'delete', id: l.id }]))}
            >×</button>
          </div>
          {l.actions.map((a) => (
            <div key={a.id} className="sm-action-row">
              {a.type === 'setBool' && (
                <>
                  <Select label="Input" value={String(a.inputId)} options={bools} pick={(v) => setProp(a.id, 'inputId', Number(v))} />
                  <Select label="Change" value={a.change ?? 'setTrue'} options={CHANGES} pick={(v) => setProp(a.id, 'boolChange', v)} />
                </>
              )}
              {a.type === 'setNumber' && (
                <>
                  <Select label="Input" value={String(a.inputId)} options={nums} pick={(v) => setProp(a.id, 'inputId', Number(v))} />
                  <NumberField
                    label="Value"
                    value={a.value}
                    step={0.1}
                    onCancel={() => live.cancel()}
                    onChange={(v, phase) => change(() => [{ op: 'set', id: a.id, key: 'value', value: v }], phase)}
                  />
                </>
              )}
              {a.type === 'fireTrigger' && (
                <Select label="Input" value={String(a.inputId)} options={trigs} pick={(v) => setProp(a.id, 'inputId', Number(v))} />
              )}
              {a.type === 'fireEvent' && (
                <Select label="Event" value={String(a.eventId)} options={eventOpts} pick={(v) => setProp(a.id, 'eventId', Number(v))} />
              )}
              <button
                type="button"
                aria-label="Delete action"
                onClick={() => edit(() => core.apply([{ op: 'delete', id: a.id }]))}
              >×</button>
            </div>
          ))}
          <select
            aria-label="Add action"
            value=""
            onChange={(e) => {
              addAction(l.id, e.target.value);
              e.currentTarget.blur();
            }}
          >
            <option value="" disabled>+ Action</option>
            <option value="setBool" disabled={bools.length === 0}>Set bool</option>
            <option value="setNumber" disabled={nums.length === 0}>Set number</option>
            <option value="fireTrigger" disabled={trigs.length === 0}>Fire trigger</option>
            <option value="fireEvent" disabled={eventOpts.length === 0}>Fire event</option>
          </select>
        </div>
      ))}
    </div>
  );
}
