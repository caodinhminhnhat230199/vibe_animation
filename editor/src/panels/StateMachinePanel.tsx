import { useEffect, useMemo, useRef, type KeyboardEvent } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type { AnimationInfo, EventInfo, StateMachineInfo, TreeNode } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { EventsPanel } from './EventsPanel';
import { InputsPanel, type LiveInputs } from './InputsPanel';
import { ListenersPanel } from './ListenersPanel';
import { Select } from './PaintSection';
import { StateGraph, type LayerDebugState } from './StateGraph';
import { Tabs } from './Timeline';
import { graphEdges, graphNodes } from './sm-graph';

const NO_EVENTS: EventInfo[] = [];

export function StateMachinePanel({ core, ui, edit, anims, machines, events = NO_EVENTS, tree = null, preview = false, liveInputs, activeStates, layerDebugStates, onForceState }: {
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  ui: Store<UiState>;
  edit: Edit;
  anims: AnimationInfo[];
  machines: StateMachineInfo[];
  events?: EventInfo[];
  tree?: TreeNode | null;
  preview?: boolean;
  liveInputs?: LiveInputs;
  activeStates?: ReadonlySet<number>;
  layerDebugStates?: LayerDebugState[];
  onForceState?: (layerIndex: number, stateId: number) => void;
}) {
  const machineId = useStore(ui, (s) => s.machine);
  const layerId = useStore(ui, (s) => s.layer);
  const selection = useStore(ui, (s) => s.selection);
  const machine = machines.find((m) => m.id === machineId) ?? machines[0] ?? null;
  const layer = machine ? (machine.layers.find((l) => l.id === layerId) ?? machine.layers[0] ?? null) : null;

  const nodes = useMemo(
    () => (layer && machine ? graphNodes(layer, anims, machine.inputs) : []),
    [layer, machine, anims],
  );
  const edges = useMemo(
    () => (layer ? graphEdges(layer, nodes) : []),
    [layer, nodes],
  );

  const nameRef = useRef<HTMLInputElement>(null);
  const live = useMemo(() => new LiveEdit(core), [core]);
  useEffect(() => () => live.commit(), [live]);
  const latched = useRef<{ id: number; name: string } | null>(null);
  useEffect(() => {
    if (nameRef.current && document.activeElement !== nameRef.current) {
      nameRef.current.value = machine?.name ?? '';
    }
  }, [machine?.id, machine?.name]);

  const addMachine = () => edit(() => {
    const [id] = core.apply([{ op: 'addStateMachine' }]);
    ui.set({ machine: id, layer: null, graphSel: null });
  });

  const addLayer = () => {
    if (!machine) return;
    edit(() => {
      const [id] = core.apply([{ op: 'addLayer', stateMachineId: machine.id }]);
      ui.set({ layer: id, graphSel: null });
    });
  };

  const onNameKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Escape') {
      e.currentTarget.value = latched.current?.name ?? machine?.name ?? '';
      latched.current = null;
      e.currentTarget.blur();
    } else if (e.key === 'Enter') {
      e.currentTarget.blur();
    }
  };

  const onNameBlur = (e: React.FocusEvent<HTMLInputElement>) => {
    const target = latched.current;
    latched.current = null;
    if (!target) return;
    const next = e.currentTarget.value.trim();
    if (next && next !== target.name) {
      edit(() => core.apply([{ op: 'set', id: target.id, key: 'name', value: next }]));
    } else {
      e.currentTarget.value = target.name;
    }
  };

  return (
    <div className={machine ? 'sm-panel has-machine' : 'sm-panel'}>
      <div className="sm-side">
        <div className="sm-side-static" inert={preview || undefined}>
          <header>
            <span>State Machines</span>
            <div className="sm-head-actions">
              <button aria-label="Add state machine" onClick={addMachine}>+</button>
              {machine && (
                <button
                  aria-label={`Delete state machine ${machine.name || `#${machine.id}`}`}
                  onClick={() => edit(() => core.apply([{ op: 'delete', id: machine.id }]))}
                >×</button>
              )}
            </div>
          </header>
          {machine && (
            <>
              <label className="field">
                <span>Machine</span>
                <Select
                  label="State machine"
                  value={String(machine.id)}
                  options={machines.map((m) => [String(m.id), m.name || `Untitled #${m.id}`])}
                  pick={(v) => {
                    const next = machines.find((m) => m.id === Number(v));
                    ui.set({ machine: Number(v), layer: next?.layers[0]?.id ?? null, graphSel: null });
                  }}
                />
              </label>
              <label className="field">
                <span>Name</span>
                <input
                  ref={nameRef}
                  aria-label="Name"
                  defaultValue={machine.name}
                  onFocus={(e) => {
                    latched.current = { id: machine.id, name: machine.name };
                    e.currentTarget.select();
                  }}
                  onKeyDown={onNameKey}
                  onBlur={onNameBlur}
                />
              </label>
            </>
          )}
        </div>
        {machine && <InputsPanel machine={machine} edit={edit} core={core} ui={ui} live={liveInputs} />}
        <div className="sm-side-static" inert={preview || undefined}>
          <EventsPanel events={events} edit={edit} core={core} />
        </div>
      </div>
      <div className="sm-main">
        {!machine ? (
          <div className="sm-empty" inert={preview || undefined}>
            <span>No state machines yet.</span>
            <button onClick={addMachine}>+ Add state machine</button>
          </div>
        ) : (
          <>
            <div className="sm-layers" inert={preview || undefined}>
              <div className="sm-layers-head">
                <span>Layers</span>
                <button aria-label="Add layer" onClick={addLayer}>+</button>
              </div>
              <Tabs
                items={machine.layers}
                current={layer?.id ?? null}
                noun="layer"
                label="Layers"
                onSelect={(l) => ui.set({ layer: l.id, graphSel: null })}
                onRename={(id, value) => edit(() => core.apply([{ op: 'set', id, key: 'name', value }]))}
                onDelete={(id) => edit(() => core.apply([{ op: 'delete', id }]))}
              />
            </div>
            {layer && (() => {
              const layerIndex = machine.layers.findIndex((l) => l.id === layer.id);
              return (
                <StateGraph
                  layer={layer}
                  nodes={nodes}
                  edges={edges}
                  anims={anims}
                  inputs={machine.inputs}
                  ui={ui}
                  edit={edit}
                  core={core}
                  live={live}
                  preview={preview}
                  activeStates={activeStates}
                  debugState={layerDebugStates?.[layerIndex]}
                  lastFiredEvent={liveInputs?.log[0]?.name}
                  onForceState={onForceState ? (sid) => onForceState(layerIndex, sid) : undefined}
                />
              );
            })()}
          </>
        )}
      </div>
      {machine && (
        <div className="sm-listeners-wrap" inert={preview || undefined}>
          <ListenersPanel
            machine={machine}
            tree={tree}
            events={events}
            selection={selection}
            edit={edit}
            core={core}
            ui={ui}
          />
        </div>
      )}
    </div>
  );
}
