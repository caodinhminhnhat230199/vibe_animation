import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { AnimationInfo, EventInfo, StateMachineInfo, TreeNode } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { BottomTab, UiState } from '../store/ui';
import type { LiveInputs } from './InputsPanel';
import type { LayerDebugState } from './StateGraph';
import { StateMachinePanel } from './StateMachinePanel';
import { Timeline } from './Timeline';

const TABS: [BottomTab, string][] = [['timeline', 'Timeline'], ['stateMachine', 'State Machine']];
const NO_EVENTS: EventInfo[] = [];

export function BottomPanel({ core, ui, edit, anims, machines, nodes, events = NO_EVENTS, tree = null, preview = false, liveInputs, activeStates, layerDebugStates, onForceState, draftLocked }: {
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  ui: Store<UiState>;
  edit: Edit;
  anims: AnimationInfo[];
  machines: StateMachineInfo[];
  nodes?: ReadonlySet<number>;
  events?: EventInfo[];
  tree?: TreeNode | null;
  preview?: boolean;
  draftLocked?: boolean;
  liveInputs?: LiveInputs;
  activeStates?: ReadonlySet<number>;
  layerDebugStates?: LayerDebugState[];
  onForceState?: (layerIndex: number, stateId: number) => void;
}) {
  const tab = useStore(ui, (s) => s.tab);
  return (
    <div className="bottom-panel" inert={draftLocked || undefined}>
      <div className="bottom-tabs" role="tablist" aria-label="Bottom panel" inert={preview || undefined}>
        {TABS.map(([id, label]) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id}
            onClick={(e) => {
              ui.set({ tab: id });
              e.currentTarget.blur();
            }}
          >
            {label}
          </button>
        ))}
      </div>
      {!preview && tab === 'timeline'
        ? <Timeline core={core} ui={ui} edit={edit} anims={anims} nodes={nodes} events={events} />
        : (
          <StateMachinePanel
            core={core}
            ui={ui}
            edit={edit}
            anims={anims}
            machines={machines}
            events={events}
            tree={tree}
            preview={preview}
            liveInputs={liveInputs}
            activeStates={activeStates}
            layerDebugStates={layerDebugStates}
            onForceState={onForceState}
          />
        )}
    </div>
  );
}
