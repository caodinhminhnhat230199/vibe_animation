// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EventInfo, InputInfo, StateMachineInfo } from '../src/core/types';
import { EventsPanel } from '../src/panels/EventsPanel';
import { InputsPanel } from '../src/panels/InputsPanel';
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
  listeners: [],
};

const EVENTS: EventInfo[] = [
  { id: 14, name: 'press', payload: '' },
  { id: 15, name: 'success', payload: 'done' },
];

function fakeCore() {
  const core = {
    apply: vi.fn(() => [100]),
    begin: vi.fn(),
    commit: vi.fn(),
    rollback: vi.fn(),
  };
  return core;
}

describe('InputsPanel & EventsPanel', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('inputs_panel', () => {
    const core = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', tab: 'stateMachine', machine: 58 });
    const edit = (run: () => void) => run();
    const view = render(<InputsPanel machine={MACHINE} edit={edit} core={core} ui={ui} />);

    const addSel = screen.getByLabelText('Add input') as HTMLSelectElement;
    addSel.focus();
    fireEvent.change(addSel, { target: { value: 'number' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addInput', stateMachineId: 58, kind: 'number' }]);
    expect(document.activeElement).not.toBe(addSel);

    core.apply.mockClear();
    fireEvent.doubleClick(screen.getByText('hover'));
    const rename = screen.getByLabelText('Input name') as HTMLInputElement;
    fireEvent.change(rename, { target: { value: 'over' } });
    fireEvent.keyDown(rename, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 59, key: 'name', value: 'over' }]);

    core.apply.mockClear();
    fireEvent.doubleClick(screen.getByText('hover'));
    const dupRename = screen.getByLabelText('Input name') as HTMLInputElement;
    fireEvent.change(dupRename, { target: { value: 'pressed' } });
    fireEvent.keyDown(dupRename, { key: 'Enter' });
    expect(core.apply).not.toHaveBeenCalled();
    expect(ui.get().status).toBe('An input named "pressed" already exists');

    fireEvent.click(screen.getByLabelText('Default hover'));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 59, key: 'boolValue', value: true }]);

    const withNumber: StateMachineInfo = {
      ...MACHINE,
      inputs: [...INPUTS, { id: 94, type: 'number', name: 'level', value: 0 }],
    };
    view.rerender(<InputsPanel machine={withNumber} edit={edit} core={core} ui={ui} />);
    const numField = screen.getByLabelText('Default level') as HTMLInputElement;
    fireEvent.focus(numField);
    fireEvent.change(numField, { target: { value: '2' } });
    fireEvent.keyDown(numField, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 94, key: 'value', value: 2 }]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete input success' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 61 }]);
  });

  it('events_panel', () => {
    const core = fakeCore();
    const edit = (run: () => void) => run();
    render(<EventsPanel events={EVENTS} edit={edit} core={core} />);

    fireEvent.click(screen.getByRole('button', { name: 'Add event' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addEvent' }]);

    core.apply.mockClear();
    fireEvent.doubleClick(screen.getByText('press'));
    const rename = screen.getByLabelText('Event name') as HTMLInputElement;
    fireEvent.change(rename, { target: { value: 'tap' } });
    fireEvent.keyDown(rename, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 14, key: 'name', value: 'tap' }]);

    core.apply.mockClear();
    fireEvent.doubleClick(screen.getByText('press'));
    const cancel = screen.getByLabelText('Event name') as HTMLInputElement;
    fireEvent.change(cancel, { target: { value: 'ignored' } });
    fireEvent.keyDown(cancel, { key: 'Escape' });
    expect(core.apply).not.toHaveBeenCalled();

    const payload = screen.getByLabelText('Payload success') as HTMLInputElement;
    payload.focus();
    fireEvent.change(payload, { target: { value: 'ok' } });
    fireEvent.keyDown(payload, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 15, key: 'payload', value: 'ok' }]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete event press' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 14 }]);
  });
});
