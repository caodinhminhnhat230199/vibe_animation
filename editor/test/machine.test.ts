import { describe, expect, it, vi } from 'vitest';
import { pruneMachine } from '../src/app/machine';
import type { StateMachineInfo } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const BUTTON: StateMachineInfo = {
  id: 58,
  name: 'Button',
  inputs: [],
  layers: [{
    id: 62,
    name: 'Main',
    states: [
      { id: 63, kind: 'entry', x: 80, y: 60 },
      { id: 65, kind: 'animation', x: 400, y: 60, animationId: 16, speed: 1, events: [] },
    ],
    transitions: [
      { id: 71, from: 63, to: 65, duration: 0, exitTime: 0, interruptible: false, interpolation: { type: 'linear' }, conditions: [] },
    ],
  }],
  listeners: [],
};

describe('machine', () => {
  it('prune_machine', () => {
    const ui = createStore<UiState>({
      ...initialUi,
      machine: 9,
      layer: 3,
      graphSel: { kind: 'state', id: 4 },
    });
    pruneMachine(ui, [BUTTON]);
    expect(ui.get()).toMatchObject({ machine: 58, layer: 62, graphSel: null });

    ui.set({ graphSel: { kind: 'transition', id: 71 } });
    const spy = vi.fn();
    ui.subscribe(spy);
    pruneMachine(ui, [BUTTON]);
    expect(spy).not.toHaveBeenCalled();

    pruneMachine(ui, []);
    expect(ui.get()).toMatchObject({ machine: null, layer: null, graphSel: null });
  });
});
