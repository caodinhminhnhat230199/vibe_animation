// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AnimationInfo, Command, EventInfo, InputInfo, LayerInfo, StateMachineInfo } from '../src/core/types';
import { SmInspector } from '../src/panels/SmInspector';
import type { GraphSel } from '../src/store/ui';

const anim = (id: number, name: string): AnimationInfo => ({
  id, name, duration: 0.1, loop: 'oneShot', speed: 1, properties: [], events: [],
});

const ANIMS = [
  anim(16, 'Idle'),
  anim(17, 'Hover'),
  anim(18, 'Pressed'),
  anim(19, 'Success'),
];

const EVENTS: EventInfo[] = [
  { id: 14, name: 'press', payload: '' },
  { id: 15, name: 'success', payload: 'done' },
];

const INPUTS: InputInfo[] = [
  { id: 59, type: 'bool', name: 'hover', value: false },
  { id: 60, type: 'bool', name: 'pressed', value: false },
  { id: 61, type: 'trigger', name: 'success' },
];

const LAYER: LayerInfo = {
  id: 62,
  name: 'Main',
  states: [
    { id: 63, kind: 'entry', x: 80, y: 60 },
    { id: 64, kind: 'any', x: 240, y: 60 },
    { id: 65, kind: 'animation', x: 400, y: 60, animationId: 16, speed: 1, events: [] },
    { id: 66, kind: 'animation', x: 560, y: 60, animationId: 17, speed: 1, events: [] },
    { id: 67, kind: 'animation', x: 720, y: 60, animationId: 18, speed: 1, events: [{ id: 68, eventId: 14, when: 'enter' }] },
    { id: 69, kind: 'animation', x: 400, y: 180, animationId: 19, speed: 1, events: [] },
  ],
  transitions: [
    { id: 70, from: 63, to: 65, duration: 0, exitTime: 0, interruptible: false, interpolation: { type: 'linear' }, conditions: [] },
    {
      id: 71, from: 65, to: 66, duration: 0.1, exitTime: 0, interruptible: true,
      interpolation: { type: 'cubic', x1: 0.25, y1: 0.1, x2: 0.25, y2: 1 },
      conditions: [{ id: 72, type: 'bool', inputId: 59, op: 'equal' }],
    },
    {
      id: 77, from: 67, to: 66, duration: 0.1, exitTime: 0, interruptible: true,
      interpolation: { type: 'linear' },
      conditions: [
        { id: 78, type: 'bool', inputId: 60, op: 'notEqual' },
        { id: 79, type: 'bool', inputId: 59, op: 'equal' },
      ],
    },
  ],
};

const MACHINE: StateMachineInfo = { id: 58, name: 'Button', inputs: INPUTS, layers: [LAYER], listeners: [] };

type LogEntry = ['begin'] | ['commit'] | ['rollback'] | ['apply', Command[]];

function setup(sel: NonNullable<GraphSel>, machine: StateMachineInfo = MACHINE, layer: LayerInfo = LAYER) {
  const log: LogEntry[] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => {
      log.push(['apply', cmds]);
      return [100];
    }),
    begin: vi.fn(() => { log.push(['begin']); }),
    commit: vi.fn(() => { log.push(['commit']); }),
    rollback: vi.fn(() => { log.push(['rollback']); }),
  };
  const edit = (run: () => void) => run();
  const renderPanel = (
    nextSel: NonNullable<GraphSel> = sel,
    nextLayer: LayerInfo = layer,
    nextMachine: StateMachineInfo = machine,
  ) => (
    <SmInspector
      core={core}
      machine={nextMachine}
      layer={nextLayer}
      sel={nextSel}
      anims={ANIMS}
      events={EVENTS}
      edit={edit}
    />
  );
  const view = render(renderPanel());
  return { log, core, view, renderPanel };
}

describe('SmInspector & Conditions', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('animation_state_fields', () => {
    const { core, view, renderPanel } = setup({ kind: 'state', id: 65 });
    const animSelect = screen.getByLabelText('Animation') as HTMLSelectElement;
    expect(animSelect.value).toBe('16');
    animSelect.focus();
    fireEvent.change(animSelect, { target: { value: '17' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 65, key: 'animationId', value: 17 }]);
    expect(document.activeElement).not.toBe(animSelect);

    const speed = screen.getByLabelText('Speed') as HTMLInputElement;
    fireEvent.focus(speed);
    fireEvent.change(speed, { target: { value: '2' } });
    fireEvent.keyDown(speed, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 65, key: 'speed', value: 2 }]);

    core.apply.mockClear();
    view.rerender(renderPanel({ kind: 'state', id: 67 }));
    expect(screen.getByText('press', { selector: '.sm-tag' })).toBeTruthy();
    const when = screen.getByLabelText('When') as HTMLSelectElement;
    expect(when.value).toBe('enter');
    fireEvent.change(when, { target: { value: 'exit' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 68, key: 'when', value: 'exit' }]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete state event press' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 68 }]);

    fireEvent.change(screen.getByLabelText('Add state event'), { target: { value: '15' } });
    expect(core.apply).toHaveBeenCalledWith([{
      op: 'create',
      object: { type: 'StateEvent', parentId: 67, props: { eventId: 15, when: 'enter' } },
    }]);
  });

  it('blend_state_fields', () => {
    const inputs: InputInfo[] = [...INPUTS, { id: 94, type: 'number', name: 'level', value: 0 }];
    const layer: LayerInfo = {
      ...LAYER,
      states: [
        ...LAYER.states,
        {
          id: 95,
          kind: 'blend1D',
          x: 100,
          y: 100,
          inputId: 94,
          blend: [{ id: 96, animationId: 16, value: 0 }],
          events: [],
        },
      ],
    };
    const machine: StateMachineInfo = { ...MACHINE, inputs, layers: [layer] };
    const { core } = setup({ kind: 'state', id: 95 }, machine, layer);

    const val = screen.getByLabelText('Value') as HTMLInputElement;
    fireEvent.focus(val);
    fireEvent.change(val, { target: { value: '0.5' } });
    fireEvent.keyDown(val, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 96, key: 'value', value: 0.5 }]);

    fireEvent.click(screen.getByRole('button', { name: 'Add blend animation' }));
    expect(core.apply).toHaveBeenCalledWith([{
      op: 'create',
      object: { type: 'BlendAnimation', parentId: 95, props: { animationId: 16, value: 1 } },
    }]);

    const inputSel = screen.getByLabelText('Input') as HTMLSelectElement;
    expect([...inputSel.options].map((o) => o.textContent)).toEqual(['level']);
  });

  it('transition_fields', () => {
    const { log, core, view, renderPanel } = setup({ kind: 'transition', id: 71 });
    expect(screen.getByRole('heading', { name: 'Idle → Hover' })).toBeTruthy();

    const duration = screen.getByLabelText('Duration') as HTMLInputElement;
    fireEvent.focus(duration);
    fireEvent.change(duration, { target: { value: '0.2' } });
    fireEvent.keyDown(duration, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 71, key: 'duration', value: 0.2 }]);

    const exitTime = screen.getByLabelText('Exit time') as HTMLInputElement;
    fireEvent.focus(exitTime);
    fireEvent.change(exitTime, { target: { value: '0.5' } });
    fireEvent.keyDown(exitTime, { key: 'Enter' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 71, key: 'exitTime', value: 0.5 }]);

    fireEvent.click(screen.getByLabelText('Interruptible'));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 71, key: 'interruptible', value: false }]);

    fireEvent.click(screen.getByRole('button', { name: 'Ease out' }));
    expect(core.apply).toHaveBeenCalledWith([{
      op: 'setInterpolation',
      ids: [71],
      interpolation: { type: 'cubic', x1: 0, y1: 0, x2: 0.58, y2: 1 },
    }]);

    log.length = 0;
    let curLayer = LAYER;
    core.apply.mockImplementation((cmds: Command[]) => {
      log.push(['apply', cmds]);
      for (const cmd of cmds) {
        if (cmd.op === 'setInterpolation') {
          curLayer = {
            ...LAYER,
            transitions: LAYER.transitions.map((t) =>
              (cmd.ids.includes(t.id) ? { ...t, interpolation: cmd.interpolation } : t)),
          };
          view.rerender(renderPanel({ kind: 'transition', id: 71 }, curLayer, { ...MACHINE, layers: [curLayer] }));
        }
      }
      return [100];
    });
    const h1 = screen.getByLabelText('Handle 1');
    const beforeCx = Number(h1.getAttribute('cx'));
    fireEvent.pointerDown(h1, { pointerId: 1, button: 0, clientX: 48, clientY: 152 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 88, clientY: 112 });
    expect(Number(screen.getByLabelText('Handle 1').getAttribute('cx'))).toBeGreaterThan(beforeCx);
    fireEvent.pointerUp(window, { pointerId: 1 });
    expect(log.map((e) => e[0])).toEqual(['begin', 'apply', 'rollback', 'begin', 'apply', 'commit']);
    const applies = log.filter((e): e is ['apply', Command[]] => e[0] === 'apply').map(([, cmds]) => cmds);
    expect(applies[0][0]).toMatchObject({ op: 'setInterpolation', ids: [71] });
    expect(applies[1]).toEqual(applies[0]);
  });

  it('conditions_list', () => {
    const { core, view, renderPanel } = setup({ kind: 'transition', id: 77 });
    const opPressed = screen.getByLabelText('Condition op pressed') as HTMLSelectElement;
    const opHover = screen.getByLabelText('Condition op hover') as HTMLSelectElement;
    expect(opPressed.value).toBe('notEqual');
    expect(opHover.value).toBe('equal');

    fireEvent.change(opPressed, { target: { value: 'equal' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 78, key: 'op', value: 'equal' }]);

    fireEvent.change(screen.getByLabelText('Add condition'), { target: { value: '61' } });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'addCondition', transitionId: 77, inputId: 61 }]);

    fireEvent.click(screen.getByRole('button', { name: 'Delete condition hover' }));
    expect(core.apply).toHaveBeenCalledWith([{ op: 'delete', id: 79 }]);

    const inputs: InputInfo[] = [...INPUTS, { id: 94, type: 'number', name: 'level', value: 0 }];
    const layer: LayerInfo = {
      ...LAYER,
      transitions: [
        {
          id: 97, from: 65, to: 66, duration: 0.1, exitTime: 0, interruptible: true,
          interpolation: { type: 'linear' },
          conditions: [
            { id: 98, type: 'number', inputId: 94, op: 'greaterOrEqual', value: 1 },
            { id: 99, type: 'trigger', inputId: 61 },
          ],
        },
      ],
    };
    const machine: StateMachineInfo = { ...MACHINE, inputs, layers: [layer] };
    view.rerender(renderPanel({ kind: 'transition', id: 97 }, layer, machine));

    const numOp = screen.getByLabelText('Condition op level') as HTMLSelectElement;
    expect([...numOp.options].map((o) => o.textContent)).toEqual(['<', '≤', '=', '≠', '≥', '>']);
    expect(screen.getByLabelText('Value')).toBeTruthy();
    const trigGroup = screen.getByRole('group', { name: 'Condition success' });
    expect(within(trigGroup).queryByLabelText('Condition op success')).toBeNull();
    expect(within(trigGroup).queryByLabelText('Value')).toBeNull();
  });

  it('fixed_states_show_a_heading', () => {
    const { view } = setup({ kind: 'state', id: 63 });
    expect(screen.getByRole('heading', { name: 'Entry state' })).toBeTruthy();
    expect(view.container.querySelectorAll('input, select, button')).toHaveLength(0);
  });
});
