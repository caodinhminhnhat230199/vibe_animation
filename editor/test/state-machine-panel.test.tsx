// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AnimationInfo, Command, StateMachineInfo } from '../src/core/types';
import { BottomPanel } from '../src/panels/BottomPanel';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const anim = (id: number, name: string): AnimationInfo => ({
  id, name, duration: 0.1, loop: 'oneShot', speed: 1, properties: [], events: [],
});

const ANIMS = [anim(16, 'Idle'), anim(17, 'Hover')];

const BUTTON: StateMachineInfo = {
  id: 58,
  name: 'Button',
  inputs: [{ id: 59, type: 'bool', name: 'hover', value: false }],
  layers: [{
    id: 62,
    name: 'Main',
    states: [
      { id: 63, kind: 'entry', x: 80, y: 60 },
      { id: 64, kind: 'any', x: 240, y: 60 },
      { id: 65, kind: 'animation', x: 400, y: 60, animationId: 16, speed: 1, events: [] },
      { id: 66, kind: 'animation', x: 560, y: 60, animationId: 17, speed: 1, events: [] },
    ],
    transitions: [
      { id: 70, from: 63, to: 65, duration: 0, exitTime: 0, interruptible: false, interpolation: { type: 'linear' }, conditions: [] },
      { id: 71, from: 65, to: 66, duration: 0.1, exitTime: 0, interruptible: true, interpolation: { type: 'linear' }, conditions: [] },
    ],
  }],
  listeners: [],
};

function setup(patch: Partial<UiState> = {}, machines: StateMachineInfo[] = [BUTTON]) {
  const calls: Command[][] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => {
      calls.push(cmds);
      return [94];
    }),
    begin: vi.fn(),
    commit: vi.fn(),
    rollback: vi.fn(),
  };
  const ui = createStore<UiState>({
    ...initialUi,
    mode: 'animate',
    tab: 'stateMachine',
    machine: 58,
    layer: 62,
    ...patch,
  });
  const edit = (run: () => void) => run();
  const view = render(
    <BottomPanel core={core} ui={ui} edit={edit} anims={ANIMS} machines={machines} nodes={new Set()} />,
  );
  return { calls, core, ui, view };
}

describe('StateMachinePanel & BottomPanel', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('bottom_tabs_switch', () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    const { ui } = setup({ tab: 'timeline' });
    expect(screen.getByLabelText('Timeline')).toBeTruthy();
    expect(screen.queryByLabelText('State machine graph')).toBeNull();
    fireEvent.click(screen.getByRole('tab', { name: 'State Machine' }));
    expect(ui.get().tab).toBe('stateMachine');
    expect(screen.getByLabelText('State machine graph')).toBeTruthy();
  });

  it('machine_header', () => {
    const { calls, ui } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Add state machine' }));
    expect(calls.at(-1)).toEqual([{ op: 'addStateMachine' }]);
    expect(ui.get().machine).toBe(94);

    const name = screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement;
    fireEvent.focus(name);
    fireEvent.change(name, { target: { value: 'Btn' } });
    fireEvent.keyDown(name, { key: 'Enter' });
    fireEvent.blur(name);
    expect(calls.at(-1)).toEqual([{ op: 'set', id: 58, key: 'name', value: 'Btn' }]);

    const nBefore = calls.length;
    fireEvent.focus(name);
    fireEvent.change(name, { target: { value: 'Tmp' } });
    fireEvent.keyDown(name, { key: 'Escape' });
    fireEvent.blur(name);
    expect(calls.length).toBe(nBefore);
    expect(name.value).toBe('Button');

    fireEvent.click(screen.getByRole('button', { name: 'Delete state machine Button' }));
    expect(calls.at(-1)).toEqual([{ op: 'delete', id: 58 }]);
  });

  it('layer_tabs', () => {
    const { calls, ui } = setup();
    const tab = screen.getByRole('tab', { name: 'Main' });
    expect(tab.getAttribute('aria-selected')).toBe('true');

    fireEvent.click(screen.getByRole('button', { name: 'Add layer' }));
    expect(calls.at(-1)).toEqual([{ op: 'addLayer', stateMachineId: 58 }]);
    expect(ui.get().layer).toBe(94);

    fireEvent.click(screen.getByRole('button', { name: 'Delete layer Main' }));
    expect(calls.at(-1)).toEqual([{ op: 'delete', id: 62 }]);

    fireEvent.doubleClick(tab);
    const input = screen.getByRole('textbox', { name: 'Layer name' });
    fireEvent.change(input, { target: { value: 'Top' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    expect(calls.at(-1)).toEqual([{ op: 'set', id: 62, key: 'name', value: 'Top' }]);
  });

  it('graph_renders_nodes_and_edges', () => {
    setup();
    expect(screen.getByRole('button', { name: 'State Entry' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'State Idle' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Transition Idle → Hover' })).toBeTruthy();
  });

  it('select_and_delete_stay_in_the_graph', () => {
    const { calls, ui } = setup();
    const winSpy = vi.fn();
    window.addEventListener('keydown', winSpy);

    const graph = screen.getByLabelText('State machine graph');
    fireEvent.click(screen.getByRole('button', { name: 'State Idle' }));
    expect(ui.get().graphSel).toEqual({ kind: 'state', id: 65 });

    graph.focus();
    fireEvent.keyDown(graph, { key: 'Backspace' });
    expect(calls.at(-1)).toEqual([{ op: 'delete', id: 65 }]);
    expect(ui.get().graphSel).toBeNull();
    expect(winSpy).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Transition Idle → Hover' }));
    fireEvent.keyDown(graph, { key: 'Delete' });
    expect(calls.at(-1)).toEqual([{ op: 'delete', id: 71 }]);
    expect(winSpy).not.toHaveBeenCalled();

    const nBefore = calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'State Entry' }));
    fireEvent.keyDown(graph, { key: 'Backspace' });
    expect(calls.length).toBe(nBefore);
    expect(ui.get().status).toBe('Entry, Any and Exit states cannot be deleted');

    document.body.focus();
    fireEvent.keyDown(document.body, { key: 'Backspace' });
    expect(winSpy).toHaveBeenCalledOnce();
    expect(calls.length).toBe(nBefore);

    winSpy.mockClear();
    graph.focus();
    fireEvent.keyDown(graph, { key: 'z', metaKey: true });
    expect(winSpy).toHaveBeenCalledOnce();
    winSpy.mockClear();
    fireEvent.keyDown(graph, { key: 'ArrowLeft' });
    expect(winSpy).not.toHaveBeenCalled();

    fireEvent.click(graph);
    expect(ui.get().graphSel).toBeNull();
    window.removeEventListener('keydown', winSpy);
  });
});
