import { useEffect, useMemo, useState, type KeyboardEvent } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type { InputInfo, InputType, StateMachineInfo } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { NumberField } from './NumberField';
import { liveChange, Select } from './PaintSection';

const KINDS: [InputType, string][] = [
  ['bool', 'Bool'],
  ['number', 'Number'],
  ['trigger', 'Trigger'],
];

export function InputsPanel({ machine, edit, core, ui }: {
  machine: StateMachineInfo;
  edit: Edit;
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  ui: Store<UiState>;
}) {
  const [renaming, setRenaming] = useState<number | null>(null);
  const live = useMemo(() => new LiveEdit(core), [core]);
  useEffect(() => () => live.commit(), [live]);
  const change = liveChange(edit, live);

  const onRenameKey = (orig: string, e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') e.currentTarget.value = orig;
    if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
  };

  const commitRename = (inp: InputInfo, raw: string) => {
    setRenaming(null);
    const name = raw.trim();
    if (!name || name === inp.name) return;
    if (machine.inputs.some((o) => o.id !== inp.id && o.name === name)) {
      ui.set({ status: `An input named "${name}" already exists` });
      return;
    }
    edit(() => core.apply([{ op: 'set', id: inp.id, key: 'name', value: name }]));
  };

  return (
    <div className="sm-list">
      <div className="sm-list-head">
        <span>Inputs</span>
        <Select
          label="Add input"
          value=""
          empty="+"
          options={KINDS}
          pick={(v) => v && edit(() => core.apply([{ op: 'addInput', stateMachineId: machine.id, kind: v as InputType }]))}
        />
      </div>
      {machine.inputs.map((inp) => (
        <div key={inp.id} className="sm-item">
          {renaming === inp.id ? (
            <input
              aria-label="Input name"
              className="sm-inline-input"
              defaultValue={inp.name}
              autoFocus
              onFocus={(e) => e.currentTarget.select()}
              onKeyDown={(e) => onRenameKey(inp.name, e)}
              onBlur={(e) => commitRename(inp, e.currentTarget.value)}
            />
          ) : (
            <span className="sm-item-name" onDoubleClick={() => setRenaming(inp.id)}>{inp.name}</span>
          )}
          {inp.type === 'bool' && (
            <input
              type="checkbox"
              aria-label={`Default ${inp.name}`}
              checked={inp.value}
              onChange={(e) => edit(() => core.apply([{ op: 'set', id: inp.id, key: 'boolValue', value: e.currentTarget.checked }]))}
            />
          )}
          {inp.type === 'number' && (
            <NumberField
              label={`Default ${inp.name}`}
              value={inp.value}
              step={0.1}
              onCancel={() => live.cancel()}
              onChange={(v, phase) => change(() => [{ op: 'set', id: inp.id, key: 'value', value: v }], phase)}
            />
          )}
          <button
            type="button"
            aria-label={`Delete input ${inp.name}`}
            onClick={() => edit(() => core.apply([{ op: 'delete', id: inp.id }]))}
          >×</button>
        </div>
      ))}
    </div>
  );
}
