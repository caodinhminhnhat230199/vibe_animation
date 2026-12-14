import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type { AnimationInfo, StateMachineInfo } from '../core/types';
import { useStore, type Store } from '../store/store';
import type { BottomTab, UiState } from '../store/ui';
import { StateMachinePanel } from './StateMachinePanel';
import { Timeline } from './Timeline';

const TABS: [BottomTab, string][] = [['timeline', 'Timeline'], ['stateMachine', 'State Machine']];

export function BottomPanel({ core, ui, edit, anims, machines, nodes }: {
  core: Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback'>;
  ui: Store<UiState>;
  edit: Edit;
  anims: AnimationInfo[];
  machines: StateMachineInfo[];
  nodes?: ReadonlySet<number>;
}) {
  const tab = useStore(ui, (s) => s.tab);
  return (
    <div className="bottom-panel">
      <div className="bottom-tabs" role="tablist" aria-label="Bottom panel">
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
      {tab === 'timeline'
        ? <Timeline core={core} ui={ui} edit={edit} anims={anims} nodes={nodes} />
        : <StateMachinePanel core={core} ui={ui} edit={edit} anims={anims} machines={machines} />}
    </div>
  );
}
