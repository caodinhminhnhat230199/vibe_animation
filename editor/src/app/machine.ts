import type { StateMachineInfo } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';

/** Keeps `ui.machine`, `ui.layer`, and `ui.graphSel` pointing at live ids after any document change. */
export function pruneMachine(ui: Store<UiState>, machines: StateMachineInfo[]): void {
  const s = ui.get();
  const sm = machines.find((m) => m.id === s.machine) ?? machines[0] ?? null;
  const machine = sm?.id ?? null;
  const layerObj = sm ? (sm.layers.find((l) => l.id === s.layer) ?? sm.layers[0] ?? null) : null;
  const layer = layerObj?.id ?? null;
  const selValid = s.graphSel && layerObj && (
    s.graphSel.kind === 'state'
      ? layerObj.states.some((st) => st.id === s.graphSel!.id)
      : layerObj.transitions.some((tr) => tr.id === s.graphSel!.id)
  );
  const graphSel = selValid ? s.graphSel : null;
  const patch: Partial<UiState> = {};
  if (machine !== s.machine) patch.machine = machine;
  if (layer !== s.layer) patch.layer = layer;
  if (graphSel !== s.graphSel) patch.graphSel = graphSel;
  if (Object.keys(patch).length > 0) ui.set(patch);
}
