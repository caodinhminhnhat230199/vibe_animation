import { useMemo } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';

export type ComponentsCore = Pick<EditorCore, 'apply'> &
  Partial<Pick<EditorCore, 'components' | 'viewModels'>>;

export function ComponentsPanel({
  core,
  artboardId,
  selection,
  revision,
  edit,
  onSelect,
}: {
  core: ComponentsCore;
  artboardId: number | null;
  selection: number[];
  revision: number;
  edit: Edit;
  onSelect?: (ids: number[]) => void;
}) {
  const data = useMemo(() => {
    void revision;
    if (!core.components || !core.viewModels) return null;
    return {
      comp: core.components(),
      vm: core.viewModels(),
    };
  }, [core, revision]);

  if (!data) return null;
  const { comp, vm } = data;
  const reusable = comp.artboards.filter((a) => a.id !== artboardId);
  const selectedInst = selection.length === 1
    ? comp.instances.find((i) => i.id === selection[0]) ?? null
    : null;
  const targetBoard = selectedInst
    ? comp.artboards.find((a) => a.id === selectedInst.artboardId) ?? null
    : null;
  const activeVmId = selectedInst?.viewModelId ?? targetBoard?.viewModelId ?? null;
  const activeVm = vm.viewModels.find((m) => m.id === activeVmId) ?? null;

  return (
    <section className="section components-panel" aria-label="Components">
      <div className="section-head">
        <span>Components</span>
        {artboardId !== null && (
          <button
            type="button"
            onClick={() => {
              edit(() => {
                const created = core.apply([{
                  op: 'create',
                  object: { type: 'Artboard', props: { name: `Component ${comp.artboards.length}`, width: 120, height: 60 } },
                }]);
                if (created[0]) onSelect?.([created[0]]);
              });
            }}
          >+ Component</button>
        )}
      </div>
      {reusable.length > 0 && artboardId !== null && (
        <div className="comp-library">
          {reusable.map((board) => (
            <div key={board.id} className="comp-row">
              <span>{board.name || `Artboard #${board.id}`}</span>
              <button
                type="button"
                onClick={() => {
                  edit(() => {
                    const count = comp.instances.length + 1;
                    const created = core.apply([{
                      op: 'create',
                      object: {
                        type: 'ComponentInstance',
                        parentId: artboardId,
                        props: {
                          name: `${(board.name || 'comp').toLowerCase()}${count}`,
                          artboardId: board.id,
                          x: 20,
                          y: 20,
                        },
                      },
                    }]);
                    if (created[0]) onSelect?.([created[0]]);
                  });
                }}
              >Insert</button>
            </div>
          ))}
        </div>
      )}
      {selectedInst && activeVm && (
        <div className="comp-overrides">
          <div className="subhead">Overrides ({activeVm.name})</div>
          {activeVm.properties.filter((p) => p.vmKind !== 'trigger').map((prop) => {
            const ov = selectedInst.overrides.find((o) => o.vmPropertyId === prop.id);
            const setOverride = (key: string, value: number | boolean | string) => {
              edit(() => {
                if (ov) {
                  core.apply([{ op: 'set', id: ov.id, key, value }]);
                } else {
                  core.apply([{
                    op: 'create',
                    object: {
                      type: 'ViewModelOverride',
                      parentId: selectedInst.id,
                      props: { vmPropertyId: prop.id, [key]: value },
                    },
                  }]);
                }
              });
            };
            if (prop.vmKind === 'string' || prop.vmKind === 'enumKind') {
              const val = ov?.stringValue ?? prop.stringValue;
              return (
                <label key={prop.id} className="field">
                  <span>{prop.name}</span>
                  <input
                    aria-label={`Override ${prop.name}`}
                    value={val}
                    onChange={(e) => setOverride('stringValue', e.currentTarget.value)}
                  />
                </label>
              );
            }
            if (prop.vmKind === 'boolean') {
              const val = ov?.boolDefault ?? prop.boolDefault;
              return (
                <label key={prop.id} className="field">
                  <span>{prop.name}</span>
                  <input
                    type="checkbox"
                    aria-label={`Override ${prop.name}`}
                    checked={val}
                    onChange={(e) => setOverride('boolDefault', e.currentTarget.checked)}
                  />
                </label>
              );
            }
            if (prop.vmKind === 'color') {
              const val = ov?.colorDefault ?? prop.colorDefault;
              return (
                <label key={prop.id} className="field">
                  <span>{prop.name}</span>
                  <input
                    aria-label={`Override ${prop.name}`}
                    value={val}
                    onChange={(e) => {
                      if (/^#[0-9a-fA-F]{8}$/.test(e.currentTarget.value)) {
                        setOverride('colorDefault', e.currentTarget.value.toUpperCase());
                      }
                    }}
                  />
                </label>
              );
            }
            const val = ov?.numberValue ?? prop.numberValue;
            return (
              <label key={prop.id} className="field">
                <span>{prop.name}</span>
                <input
                  type="number"
                  aria-label={`Override ${prop.name}`}
                  value={val}
                  onChange={(e) => {
                    const n = Number(e.currentTarget.value);
                    if (Number.isFinite(n)) setOverride('numberValue', n);
                  }}
                />
              </label>
            );
          })}
        </div>
      )}
    </section>
  );
}
