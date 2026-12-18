import { useMemo, useState } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { ViewModelPropKind } from '../core/types';

export type ViewModelCore = Pick<EditorCore, 'apply'> &
  Partial<Pick<
    EditorCore,
    | 'viewModels'
    | 'playVmProperties'
    | 'playVmSetNumber'
    | 'playVmSetBool'
    | 'playVmSetString'
    | 'playVmSetColor'
    | 'playVmFireTrigger'
  >>;

export function ViewModelPanel({
  core,
  artboardId,
  selection,
  revision,
  edit,
  preview = false,
}: {
  core: ViewModelCore;
  artboardId: number | null;
  selection: number[];
  revision: number;
  edit: Edit;
  preview?: boolean;
}) {
  const [newPropKind, setNewPropKind] = useState<ViewModelPropKind>('string');
  const [bindTargetProp, setBindTargetProp] = useState('x');

  const data = useMemo(() => {
    void revision;
    if (preview && core.playVmProperties) {
      try {
        return { mode: 'preview' as const, live: core.playVmProperties() };
      } catch {
        return null;
      }
    }
    if (!core.viewModels) return null;
    return { mode: 'edit' as const, info: core.viewModels() };
  }, [core, revision, preview]);

  if (!data) return null;

  if (data.mode === 'preview') {
    if (data.live.length === 0) return null;
    return (
      <section className="section vm-panel" aria-label="ViewModel Live">
        <div className="section-head"><span>ViewModel Live</span></div>
        {data.live.map((p) => {
          if (p.kind === 'trigger') {
            return (
              <div key={p.name} className="field">
                <span>{p.name}</span>
                <button type="button" onClick={() => core.playVmFireTrigger?.(p.name)}>Fire</button>
              </div>
            );
          }
          if (p.kind === 'boolean') {
            return (
              <label key={p.name} className="field">
                <span>{p.name}</span>
                <input
                  type="checkbox"
                  aria-label={`Live ${p.name}`}
                  checked={p.value === true}
                  onChange={(e) => core.playVmSetBool?.(p.name, e.currentTarget.checked)}
                />
              </label>
            );
          }
          if (p.kind === 'number') {
            return (
              <label key={p.name} className="field">
                <span>{p.name}</span>
                <input
                  type="number"
                  aria-label={`Live ${p.name}`}
                  value={typeof p.value === 'number' ? p.value : 0}
                  onChange={(e) => {
                    const n = Number(e.currentTarget.value);
                    if (Number.isFinite(n)) core.playVmSetNumber?.(p.name, n);
                  }}
                />
              </label>
            );
          }
          if (p.kind === 'color') {
            const hex = `#${((typeof p.value === 'number' ? p.value : 0) >>> 0).toString(16).padStart(8, '0').toUpperCase()}`;
            return (
              <label key={p.name} className="field">
                <span>{p.name}</span>
                <input
                  aria-label={`Live ${p.name}`}
                  defaultValue={hex}
                  onChange={(e) => {
                    const m = /^#([0-9a-fA-F]{8})$/.exec(e.currentTarget.value);
                    if (m) core.playVmSetColor?.(p.name, parseInt(m[1], 16) >>> 0);
                  }}
                />
              </label>
            );
          }
          return (
            <label key={p.name} className="field">
              <span>{p.name}</span>
              <input
                aria-label={`Live ${p.name}`}
                value={typeof p.value === 'string' ? p.value : ''}
                onChange={(e) => core.playVmSetString?.(p.name, e.currentTarget.value)}
              />
            </label>
          );
        })}
      </section>
    );
  }

  const { info } = data;
  const firstVm = info.viewModels[0] ?? null;

  return (
    <section className="section vm-panel" aria-label="ViewModels">
      <div className="section-head">
        <span>ViewModels</span>
        <button
          type="button"
          onClick={() => {
            edit(() => {
              const name = `ViewModel ${info.viewModels.length + 1}`;
              const created = core.apply([{ op: 'create', object: { type: 'ViewModel', props: { name } } }]);
              if (created[0] && artboardId !== null && !firstVm) {
                core.apply([{ op: 'set', id: artboardId, key: 'viewModelId', value: created[0] }]);
              }
            });
          }}
        >+ ViewModel</button>
      </div>
      {info.viewModels.map((vm) => (
        <div key={vm.id} className="vm-block">
          <div className="subhead">
            <span>{vm.name || `VM #${vm.id}`}</span>
            <select
              aria-label={`Property kind for ${vm.name || vm.id}`}
              value={newPropKind}
              onChange={(e) => setNewPropKind(e.currentTarget.value as ViewModelPropKind)}
            >
              <option value="string">string</option>
              <option value="number">number</option>
              <option value="boolean">boolean</option>
              <option value="color">color</option>
              <option value="trigger">trigger</option>
              <option value="enumKind">enumKind</option>
            </select>
            <button
              type="button"
              onClick={() => {
                edit(() => {
                  core.apply([{
                    op: 'create',
                    object: {
                      type: 'ViewModelProperty',
                      parentId: vm.id,
                      props: { name: `prop${vm.properties.length + 1}`, vmKind: newPropKind },
                    },
                  }]);
                });
              }}
            >+ Prop</button>
          </div>
          {vm.properties.map((p) => (
            <div key={p.id} className="vm-prop-row">
              <span>{p.name} ({p.vmKind})</span>
              {selection.length === 1 && (
                <button
                  type="button"
                  onClick={() => {
                    edit(() => {
                      core.apply([{
                        op: 'create',
                        object: {
                          type: 'PropertyBinding',
                          parentId: selection[0],
                          props: { vmPropertyId: p.id, targetProperty: bindTargetProp, bindingDir: 'vmToTarget' },
                        },
                      }]);
                    });
                  }}
                >Bind</button>
              )}
            </div>
          ))}
        </div>
      ))}
      {selection.length === 1 && firstVm && (
        <label className="field">
          <span>Bind target</span>
          <input
            aria-label="Bind target property"
            value={bindTargetProp}
            onChange={(e) => setBindTargetProp(e.currentTarget.value)}
          />
        </label>
      )}
    </section>
  );
}
