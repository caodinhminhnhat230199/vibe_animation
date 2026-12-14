// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EventInfo, InputInfo, StateMachineInfo, TreeNode } from '../src/core/types';
import { ListenersPanel } from '../src/panels/ListenersPanel';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const INPUTS: InputInfo[] = [
  { id: 59, type: 'bool', name: 'hover', value: false },
  { id: 60, type: 'bool', name: 'pressed', value: false },
  { id: 61, type: 'trigger', name: 'success' },
];

const MACHINE: StateMachineInfo = {
  id: 58,
  name: 'Button',
  inputs: INPUTS,
  layers: [],
  listeners: [
    {
      id: 85,
      targetId: 2,
      pointerEvent: 'enter',
      actions: [{ id: 86, type: 'setBool', inputId: 59, change: 'setTrue' }],
    },
    {
      id: 87,
      targetId: 2,
      pointerEvent: 'exit',
      actions: [
        { id: 88, type: 'setBool', inputId: 59, change: 'setFalse' },
        { id: 89, type: 'setBool', inputId: 60, change: 'setFalse' },
      ],
    },
  ],
};

const TREE: TreeNode = {
  id: 1,
  type: 'Artboard',
  name: 'Artboard',
  children: [
    { id: 2, type: 'Shape', name: 'Body', children: [] },
    { id: 6, type: 'Shape', name: 'Check', children: [] },
  ],
};

const EVENTS: EventInfo[] = [
  { id: 14, name: 'press', payload: '' },
  { id: 15, name: 'success', payload: 'done' },
];

function setup(selection: number[] = [], tree: TreeNode | null = TREE, machine: StateMachineInfo = MACHINE) {
  const core = {
    apply: vi.fn(() => [100]),
    begin: vi.fn(),
    commit: vi.fn(),
    rollback: vi.fn(),
  };
  const ui = createStore<UiState>({ ...initialUi, mode: 'animate', tab: 'stateMachine', machine: 58, selection });
  const edit = (run: () => void) => run();
  const renderPanel = (nextSel: number[] = selection, nextTree: TreeNode | null = tree, nextMachine: StateMachineInfo = machine) => (
    <ListenersPanel
      machine={nextMachine}
      tree={nextTree}
      events={EVENTS}
      selection={nextSel}
      edit={edit}
      core={core}
      ui={ui}
    />
  );
  const view = render(renderPanel());
  return { core, ui, view, renderPanel };
}

describe('ListenersPanel', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('add_listener_targets_the_selection', () => {
    const { core, ui, view, renderPanel } = setup([6]);
    fireEvent.click(screen.getByRole('button', { name: 'Add listener' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addListener', stateMachineId: 58, targetId: 6 }]);

    core.apply.mockClear();
    view.rerender(renderPanel([]));
    fireEvent.click(screen.getByRole('button', { name: 'Add listener' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addListener', stateMachineId: 58, targetId: 2 }]);

    core.apply.mockClear();
    view.rerender(renderPanel([], null));
    fireEvent.click(screen.getByRole('button', { name: 'Add listener' }));
    expect(core.apply).not.toHaveBeenCalled();
    expect(ui.get().status).toBe('Add a shape first');
  });

  it('listener_fields', () => {
    const { core } = setup();
    const card1 = screen.getByRole('group', { name: 'Listener 1' });
    const target = within(card1).getByLabelText('Target') as HTMLSelectElement;
    const pointer = within(card1).getByLabelText('Pointer') as HTMLSelectElement;
    expect(target.value).toBe('2');
    expect(pointer.value).toBe('enter');

    target.focus();
    fireEvent.change(target, { target: { value: '6' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 85, key: 'targetId', value: 6 }]);
    expect(document.activeElement).not.toBe(target);

    pointer.focus();
    fireEvent.change(pointer, { target: { value: 'down' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 85, key: 'pointerEvent', value: 'down' }]);
    expect(document.activeElement).not.toBe(pointer);

    fireEvent.click(within(card1).getByRole('button', { name: 'Delete listener 1' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 85 }]);
  });

  it('actions', () => {
    const { core, view, renderPanel } = setup();
    const card2 = screen.getByRole('group', { name: 'Listener 2' });
    const inputs = within(card2).getAllByLabelText('Input') as HTMLSelectElement[];
    const changes = within(card2).getAllByLabelText('Change') as HTMLSelectElement[];

    expect([...inputs[0].options].map((o) => o.textContent)).toEqual(['hover', 'pressed']);
    fireEvent.change(changes[0], { target: { value: 'toggle' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 88, key: 'boolChange', value: 'toggle' }]);

    fireEvent.click(within(card2).getAllByRole('button', { name: 'Delete action' })[0]);
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 88 }]);

    const addSel = within(card2).getByLabelText('Add action') as HTMLSelectElement;
    const setNumOpt = [...addSel.options].find((o) => o.value === 'setNumber')!;
    expect(setNumOpt.disabled).toBe(true);

    addSel.focus();
    fireEvent.change(addSel, { target: { value: 'fireEvent' } });
    expect(core.apply).toHaveBeenCalledWith([{
      op: 'addListenerAction',
      listenerId: 87,
      action: { type: 'fireEvent', eventId: 14 },
    }]);
    expect(document.activeElement).not.toBe(addSel);

    const withNum: StateMachineInfo = {
      ...MACHINE,
      inputs: [...INPUTS, { id: 94, type: 'number', name: 'level', value: 0 }],
    };
    view.rerender(renderPanel([], TREE, withNum));
    const card2b = screen.getByRole('group', { name: 'Listener 2' });
    const addSelB = within(card2b).getByLabelText('Add action') as HTMLSelectElement;
    expect([...addSelB.options].find((o) => o.value === 'setNumber')!.disabled).toBe(false);
    fireEvent.change(addSelB, { target: { value: 'setNumber' } });
    expect(core.apply).toHaveBeenCalledWith([{
      op: 'addListenerAction',
      listenerId: 87,
      action: { type: 'setNumber', inputId: 94, value: 0 },
    }]);
  });
});
