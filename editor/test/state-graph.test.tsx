// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LiveEdit } from '../src/core/live';
import type { AnimationInfo, Command, InputInfo, LayerInfo } from '../src/core/types';
import { StateGraph } from '../src/panels/StateGraph';
import { fitView, graphEdges, graphNodes } from '../src/panels/sm-graph';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const anim = (id: number, name: string): AnimationInfo => ({
  id, name, duration: 0.1, loop: 'oneShot', speed: 1, properties: [], events: [],
});

const ANIMS = [anim(16, 'Idle'), anim(17, 'Hover')];
const INPUTS: InputInfo[] = [{ id: 59, type: 'bool', name: 'hover', value: false }];

const LAYER: LayerInfo = {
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
};

type LogEntry = ['begin'] | ['commit'] | ['rollback'] | ['apply', Command[]];

function setup(inputs: InputInfo[] = INPUTS, patch: Partial<UiState> = {}) {
  const log: LogEntry[] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => {
      log.push(['apply', cmds]);
      return [94];
    }),
    begin: vi.fn(() => { log.push(['begin']); }),
    commit: vi.fn(() => { log.push(['commit']); }),
    rollback: vi.fn(() => { log.push(['rollback']); }),
  };
  const live = new LiveEdit(core);
  const ui = createStore<UiState>({
    ...initialUi,
    mode: 'animate',
    tab: 'stateMachine',
    machine: 58,
    layer: LAYER.id,
    ...patch,
  });
  const edit = (run: () => void) => run();
  const nodes = graphNodes(LAYER, ANIMS, inputs);
  const edges = graphEdges(LAYER, nodes);
  const view = render(
    <StateGraph
      layer={LAYER}
      nodes={nodes}
      edges={edges}
      anims={ANIMS}
      inputs={inputs}
      ui={ui}
      edit={edit}
      core={core}
      live={live}
    />,
  );
  return { log, core, live, ui, nodes, view };
}

describe('StateGraph gestures', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('node_drag_is_one_live_edit', () => {
    const { log, ui } = setup();
    const idle = screen.getByRole('button', { name: 'State Idle' });

    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 440, clientY: 80 });
    const move = [
      { op: 'set', id: 65, key: 'x', value: 440 },
      { op: 'set', id: 65, key: 'y', value: 80 },
    ] satisfies Command[];
    expect(log).toEqual([
      ['begin'],
      ['apply', move],
      ['rollback'],
      ['begin'],
      ['apply', move],
      ['commit'],
    ]);

    log.length = 0;
    ui.set({ graphSel: null });
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 400, clientY: 60 });
    expect(log).toEqual([]);
    expect(ui.get().graphSel).toEqual({ kind: 'state', id: 65 });

    log.length = 0;
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 400, clientY: 60 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 400, clientY: 60 });
    expect(log.at(-1)).toEqual(['rollback']);
    expect(log.some((e) => e[0] === 'commit')).toBe(false);

    log.length = 0;
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 440, clientY: 80 });
    expect(log.at(-1)).toEqual(['rollback']);
    expect(log.some((e) => e[0] === 'commit')).toBe(false);

    log.length = 0;
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.pointerCancel(window, { pointerId: 1 });
    expect(log.at(-1)).toEqual(['rollback']);
    expect(log.some((e) => e[0] === 'commit')).toBe(false);

    log.length = 0;
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.blur(window);
    expect(log.at(-1)).toEqual(['rollback']);
    expect(log.some((e) => e[0] === 'commit')).toBe(false);

    log.length = 0;
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 440, clientY: 80 });
    fireEvent.pointerDown(window, { pointerId: 2, button: 0 });
    expect(log.at(-1)).toEqual(['rollback']);
    expect(log.some((e) => e[0] === 'commit')).toBe(false);
  });

  it('graph_drag_gate', () => {
    const { core } = setup();
    const graph = screen.getByLabelText('State machine graph');
    const idle = screen.getByRole('button', { name: 'State Idle' });

    const keySpy = vi.fn();
    const pasteSpy = vi.fn();
    window.addEventListener('keydown', keySpy);
    window.addEventListener('paste', pasteSpy);

    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 400, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 420, clientY: 60 });
    const count = core.apply.mock.calls.length;

    fireEvent.keyDown(graph, { key: 'Backspace' });
    fireEvent.keyDown(graph, { key: 'z', metaKey: true });
    window.dispatchEvent(new Event('paste', { bubbles: true, cancelable: true }));
    expect(keySpy).not.toHaveBeenCalled();
    expect(pasteSpy).not.toHaveBeenCalled();
    expect(core.apply).toHaveBeenCalledTimes(count);

    fireEvent.pointerUp(window, { pointerId: 1, clientX: 420, clientY: 60 });
    graph.focus();
    fireEvent.keyDown(graph, { key: 'Backspace' });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 65 }]);

    window.removeEventListener('keydown', keySpy);
    window.removeEventListener('paste', pasteSpy);
  });

  it('connect_creates_one_transition', async () => {
    const { core, ui, view } = setup();
    const graph = screen.getByLabelText('State machine graph');
    const port = screen.getByRole('button', { name: 'Connect Idle' });
    const idle = screen.getByRole('button', { name: 'State Idle' });

    fireEvent.pointerDown(port, { pointerId: 1, button: 0, clientX: 460, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 560, clientY: 60 });
    expect(view.container.querySelector('.sm-band')).not.toBeNull();
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 560, clientY: 60 });
    expect(view.container.querySelector('.sm-band')).toBeNull();
    expect(core.apply).toHaveBeenCalledTimes(1);
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addTransition', fromId: 65, toId: 66 }]);
    expect(ui.get().graphSel).toEqual({ kind: 'transition', id: 94 });

    // A trailing click on a node after connect does not overwrite the new transition selection,
    // and once cleared, a later background click clears selection normally.
    fireEvent.click(idle);
    expect(ui.get().graphSel).toEqual({ kind: 'transition', id: 94 });
    await new Promise((r) => setTimeout(r, 0));
    fireEvent.click(graph);
    expect(ui.get().graphSel).toBeNull();

    core.apply.mockClear();
    fireEvent.pointerDown(port, { pointerId: 1, button: 0, clientX: 460, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 80, clientY: 60 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 80, clientY: 60 });
    expect(core.apply).not.toHaveBeenCalled();
    expect(ui.get().status).toBe('Transitions cannot end at Entry or Any');

    fireEvent.pointerDown(port, { pointerId: 1, button: 0, clientX: 460, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 330, clientY: 120 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 330, clientY: 120 });
    expect(core.apply).not.toHaveBeenCalled();

    fireEvent.pointerDown(port, { pointerId: 1, button: 0, clientX: 460, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 560, clientY: 60 });
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 560, clientY: 60 });
    expect(core.apply).not.toHaveBeenCalled();
  });

  it('add_states', () => {
    const { core, ui } = setup();
    const select = screen.getByLabelText('Add animation state');
    select.focus();
    fireEvent.change(select, { target: { value: '17' } });

    expect(core.apply).toHaveBeenCalledWith([{
      op: 'addState',
      layerId: 62,
      kind: 'animation',
      x: 300,
      y: 100,
      animationId: 17,
    }]);
    expect(ui.get().graphSel).toEqual({ kind: 'state', id: 94 });
    expect(document.activeElement).not.toBe(select);

    const blendBtn = screen.getByRole('button', { name: 'Add blend state' }) as HTMLButtonElement;
    expect(blendBtn.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Add exit state' }));
    expect(core.apply).toHaveBeenLastCalledWith([{
      op: 'addState',
      layerId: 62,
      kind: 'exit',
      x: 300,
      y: 100,
    }]);
    expect(screen.queryByRole('button', { name: 'Add entry state' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Add any state' })).toBeNull();

    cleanup();
    const { core: blendCore } = setup([{ id: 59, type: 'number', name: 'level', value: 0 }]);
    const enabledBlend = screen.getByRole('button', { name: 'Add blend state' }) as HTMLButtonElement;
    expect(enabledBlend.disabled).toBe(false);
    fireEvent.click(enabledBlend);
    expect(blendCore.apply).toHaveBeenCalledWith([{
      op: 'addState',
      layerId: 62,
      kind: 'blend1D',
      x: 300,
      y: 100,
      inputId: 59,
    }]);
  });

  it('zoom_and_pan', () => {
    const { core, nodes, view } = setup();
    const svg = view.container.querySelector('svg')!;
    const g = view.container.querySelector('g[data-view]')!;

    fireEvent.wheel(svg, { ctrlKey: true, deltaY: -50, clientX: 0, clientY: 0 });
    expect(g.getAttribute('transform')).toBe('translate(0 0) scale(2)');

    const idle = screen.getByRole('button', { name: 'State Idle' });
    fireEvent.pointerDown(idle, { pointerId: 1, button: 0, clientX: 0, clientY: 0 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 5, clientY: 3 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 5, clientY: 3 });
    expect(core.apply).toHaveBeenLastCalledWith([
      { op: 'set', id: 65, key: 'x', value: 403 },
      { op: 'set', id: 65, key: 'y', value: 62 },
    ]);
    core.apply.mockClear();

    fireEvent.pointerDown(svg, { pointerId: 1, button: 0, clientX: 330, clientY: 120 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 350, clientY: 130 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 350, clientY: 130 });
    expect(g.getAttribute('transform')).toBe('translate(20 10) scale(2)');
    expect(core.apply).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Fit' }));
    const fit = fitView(nodes, 600, 200);
    expect(g.getAttribute('transform')).toBe(`translate(${fit.x} ${fit.y}) scale(${fit.zoom})`);
  });

  it('preview_debugger_shows_progress_event_and_force_state', () => {
    const core = { apply: vi.fn(() => [94]), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const live = new LiveEdit(core);
    const ui = createStore<UiState>({
      ...initialUi,
      mode: 'animate',
      tab: 'stateMachine',
      machine: 58,
      layer: LAYER.id,
    });
    const nodes = graphNodes(LAYER, ANIMS, INPUTS);
    const edges = graphEdges(LAYER, nodes);
    const onForceState = vi.fn();
    render(
      <StateGraph
        layer={LAYER}
        nodes={nodes}
        edges={edges}
        anims={ANIMS}
        inputs={INPUTS}
        ui={ui}
        edit={(run) => run()}
        core={core}
        live={live}
        preview
        activeStates={new Set([66])}
        debugState={{ layerIndex: 0, activeStateId: 66, activeStateName: 'Hover', mixFromStateId: 65, mixProgress: 0.5 }}
        lastFiredEvent="HoverEnter"
        onForceState={onForceState}
      />,
    );

    expect(screen.getByTestId('sm-progress-66')).toBeTruthy();
    expect(screen.getByTestId('sm-firing-event').textContent).toContain('HoverEnter');
    const forceHover = screen.getByRole('button', { name: 'Force Hover' });
    fireEvent.click(forceHover);
    expect(onForceState).toHaveBeenCalledWith(66);

    const port = screen.getByRole('button', { name: 'Connect Idle' });
    fireEvent.pointerDown(port, { pointerId: 1, button: 0, clientX: 460, clientY: 60 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 560, clientY: 60 });
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 560, clientY: 60 });
    expect(core.apply).not.toHaveBeenCalled();
  });
});
