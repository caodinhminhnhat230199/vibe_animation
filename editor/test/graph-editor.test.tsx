// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LiveEdit } from '../src/core/live';
import type { AnimationInfo, Command, Interpolation } from '../src/core/types';
import { GraphEditor } from '../src/panels/GraphEditor';

const ease = { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } as const;

/** bounce.vbie.json's animation, with the y and rotation segments' interpolations `first` and `second`. */
const bounce = (first: Interpolation = ease, second: Interpolation = ease): AnimationInfo => ({
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [
    { id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: first }, { id: 10, time: 1, value: 160, interpolation: { type: 'linear' } }] },
    { id: 11, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'rotation', keyframes: [
      { id: 12, time: 0, value: 0, interpolation: second }, { id: 13, time: 1, value: 3.14, interpolation: { type: 'linear' } }] },
  ],
  events: [],
});

/** The fake core records every call in order. */
function setup(keys: number[], first?: Interpolation, second?: Interpolation) {
  const calls: unknown[] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => { calls.push(['apply', cmds]); return []; }),
    begin: () => void calls.push('begin'), commit: () => void calls.push('commit'), rollback: () => void calls.push('rollback'),
  };
  const live = new LiveEdit(core);
  const edit = (run: () => void) => run();
  const view = render(<GraphEditor anim={bounce(first, second)} keys={keys} live={live} edit={edit} />);
  const set = (ids: number[], interpolation: Interpolation) => [{ op: 'setInterpolation', ids, interpolation }];
  return { calls, core, view, set };
}

/** Curve space → client px (the SVG sits at 0, 0 in jsdom): x = 8 + 160·x, y = 8 + 160·(1 − y). */
const px = (x: number, y: number) => ({ clientX: 8 + 160 * x, clientY: 8 + 160 * (1 - y) });
const elastic = (amplitude: number): Interpolation => ({ type: 'elastic', amplitude, period: 0.3, easing: 'easeOut' });
const typeIn = (name: string, text: string) => {
  const input = screen.getByRole('textbox', { name });
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: text } });
  fireEvent.keyDown(input, { key: 'Enter' });
};

describe('GraphEditor', () => {
  afterEach(cleanup);

  it('preset_applies_to_every_selected_segment', () => {
    const { core, set } = setup([9, 12]);
    fireEvent.click(screen.getByRole('button', { name: 'Ease out' }));
    expect(core.apply).toHaveBeenLastCalledWith(set([9, 12], { type: 'cubic', x1: 0, y1: 0, x2: 0.58, y2: 1 }));
    fireEvent.click(screen.getByRole('button', { name: 'Linear' }));
    expect(core.apply).toHaveBeenLastCalledWith(set([9, 12], { type: 'linear' }));
  });

  it('handle_drag_is_one_live_edit', () => {
    const { calls } = setup([9]);
    const handle = screen.getByLabelText('Handle 2');
    fireEvent.pointerDown(handle, { pointerId: 1, button: 0, ...px(0.58, 1) });
    fireEvent.pointerMove(handle, { pointerId: 1, buttons: 1, ...px(0.8, 0.75) });
    fireEvent.pointerUp(handle, { pointerId: 1, ...px(0.8, 0.75) });
    expect(calls.map((c) => (typeof c === 'string' ? c : 'apply'))).toEqual(['begin', 'apply', 'rollback', 'begin', 'apply', 'commit']);
    const [, [last]] = calls.at(-2) as ['apply', [{ interpolation: Interpolation }]];
    expect(last.interpolation).toMatchObject({ type: 'cubic', x1: 0.42, y1: 0 });
    expect((last.interpolation as typeof ease).x2).toBeCloseTo(0.8);
    expect((last.interpolation as typeof ease).y2).toBeCloseTo(0.75);
  });

  it('handle_drag_applies_to_every_segment_and_every_exit_rolls_back', () => {
    const { calls, view } = setup([9, 12]);
    const drag = (id: number) => {
      const handle = screen.getByLabelText('Handle 1');
      fireEvent.pointerDown(handle, { pointerId: id, button: 0, ...px(0.42, 0) });
      fireEvent.pointerMove(handle, { pointerId: id, buttons: 1, ...px(0.2, 0.1) });
    };
    drag(1);
    expect((calls[1] as ['apply', [{ ids: number[] }]])[1][0].ids).toEqual([9, 12]);
    fireEvent.keyDown(window, { key: 'Escape' });
    drag(2);
    fireEvent.pointerMove(window, { pointerId: 2, buttons: 0, ...px(0.3, 0.1) }); // the pointer-up was lost
    drag(3);
    fireEvent.blur(window);
    drag(4);
    fireEvent.pointerDown(document.body, { pointerId: 5, button: 0 }); // a second pointer
    drag(6);
    view.unmount();
    expect(calls.filter((c) => typeof c === 'string')).toEqual(Array(5).fill(['begin', 'rollback']).flat());
  });

  it('type_select_switches', () => {
    const { core, set } = setup([9]);
    const type = screen.getByRole('combobox', { name: 'Interpolation' });
    type.focus();
    fireEvent.change(type, { target: { value: 'elastic' } });
    expect(core.apply).toHaveBeenLastCalledWith(set([9], { type: 'elastic' }));
    expect(document.activeElement).not.toBe(type);
    cleanup();

    const elastic = setup([9], { type: 'elastic', amplitude: 1, period: 0.3, easing: 'easeOut' });
    typeIn('Amplitude', '1.5');
    expect(elastic.core.apply).toHaveBeenLastCalledWith(
      elastic.set([9], { type: 'elastic', amplitude: 1.5, period: 0.3, easing: 'easeOut' }));
    fireEvent.change(screen.getByRole('combobox', { name: 'Easing' }), { target: { value: 'easeIn' } });
    expect(elastic.core.apply).toHaveBeenLastCalledWith(
      elastic.set([9], { type: 'elastic', amplitude: 1, period: 0.3, easing: 'easeIn' }));
    cleanup();

    const spring = setup([9], { type: 'spring', mass: 1, stiffness: 100, damping: 10 });
    typeIn('Stiffness', '200');
    expect(spring.core.apply).toHaveBeenLastCalledWith(spring.set([9], { type: 'spring', mass: 1, stiffness: 200, damping: 10 }));
  });

  it('handle_1_moves_alone_and_keeps_the_press_offset', () => {
    const { calls } = setup([9]);
    const handle = screen.getByLabelText('Handle 1');
    const at = px(0.42, 0);
    fireEvent.pointerDown(handle, { pointerId: 1, button: 0, clientX: at.clientX + 3, clientY: at.clientY }); // 3 px off centre
    fireEvent.pointerMove(handle, { pointerId: 1, buttons: 1, clientX: at.clientX + 3 + 16, clientY: at.clientY - 32 });
    fireEvent.pointerUp(handle, { pointerId: 1 });
    const [, [last]] = calls.at(-2) as ['apply', [{ interpolation: Interpolation }]];
    expect(last.interpolation).toMatchObject({ type: 'cubic', x2: 0.58, y2: 1 });
    expect((last.interpolation as typeof ease).x1).toBeCloseTo(0.52); // 0.42 + 16/160, no 3 px jump
    expect((last.interpolation as typeof ease).y1).toBeCloseTo(0.2);
    expect(calls.at(-1)).toBe('commit');
  });

  it('esc_cancel_and_lost_capture_roll_back', () => {
    const { calls } = setup([9]);
    const drag = (id: number) => {
      const handle = screen.getByLabelText('Handle 2');
      fireEvent.pointerDown(handle, { pointerId: id, button: 0, ...px(0.58, 1) });
      fireEvent.pointerMove(handle, { pointerId: id, buttons: 1, ...px(0.7, 0.9) });
      return handle;
    };
    const below = vi.fn();
    document.addEventListener('keydown', below);
    drag(1);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    document.removeEventListener('keydown', below);
    expect(below).not.toHaveBeenCalled(); // stopped in the window capture phase
    fireEvent.pointerCancel(drag(2), { pointerId: 2 });
    fireEvent.lostPointerCapture(drag(3), { pointerId: 3 });
    fireEvent.pointerUp(screen.getByLabelText('Handle 2'), { pointerId: 3 }); // over: no commit
    expect(calls.filter((c) => typeof c === 'string')).toEqual(['begin', 'rollback', 'begin', 'rollback', 'begin', 'rollback']);
  });

  it('a_param_edit_keeps_each_segments_other_params', () => {
    const { calls } = setup([9, 12], elastic(1), elastic(2));
    expect(screen.getByRole('textbox', { name: 'Amplitude' })).toHaveProperty('placeholder', 'Mixed');
    typeIn('Period', '0.5');
    expect(calls).toEqual([['apply', [
      { op: 'setInterpolation', ids: [9], interpolation: { type: 'elastic', amplitude: 1, period: 0.5, easing: 'easeOut' } },
      { op: 'setInterpolation', ids: [12], interpolation: { type: 'elastic', amplitude: 2, period: 0.5, easing: 'easeOut' } },
    ]]]); // one apply: one undo step

    calls.length = 0;
    const label = screen.getByText('Amplitude');
    fireEvent.pointerDown(label, { pointerId: 1, button: 0, clientX: 100 });
    fireEvent.pointerMove(label, { pointerId: 1, buttons: 1, clientX: 110 }); // a Mixed scrub: +0.1 each
    fireEvent.pointerUp(label, { pointerId: 1, clientX: 110 });
    expect(calls.at(-2)).toEqual(['apply', [
      { op: 'setInterpolation', ids: [9], interpolation: { type: 'elastic', amplitude: 1.1, period: 0.3, easing: 'easeOut' } },
      { op: 'setInterpolation', ids: [12], interpolation: { type: 'elastic', amplitude: 2.1, period: 0.3, easing: 'easeOut' } },
    ]]);
    expect(calls.at(-1)).toBe('commit');
  });

  it('a_mixed_scrub_reads_the_start_state_across_rerenders', () => {
    // A core-like fake: previews change the interpolations, rollback restores them, and the panel re-renders with
    // the previewed animation between moves (as App does on every revision).
    let state: Record<number, Interpolation> = { 9: elastic(1), 12: elastic(2) };
    let saved = state;
    const applied: Command[][] = [];
    const core = {
      apply: (cmds: Command[]) => {
        applied.push(cmds);
        state = { ...state };
        for (const c of cmds) if (c.op === 'setInterpolation') for (const id of c.ids) state[id] = c.interpolation;
        return [];
      },
      begin: () => void (saved = state), commit: () => {}, rollback: () => void (state = saved),
    };
    const live = new LiveEdit(core);
    const edit = (run: () => void) => run();
    const ui = () => <GraphEditor anim={bounce(state[9], state[12])} keys={[9, 12]} live={live} edit={edit} />;
    const view = render(ui());
    const label = () => screen.getByText('Amplitude');
    fireEvent.pointerDown(label(), { pointerId: 1, button: 0, clientX: 100 });
    fireEvent.pointerMove(label(), { pointerId: 1, buttons: 1, clientX: 110 });
    view.rerender(ui());
    fireEvent.pointerMove(label(), { pointerId: 1, buttons: 1, clientX: 120 });
    view.rerender(ui());
    fireEvent.pointerUp(label(), { pointerId: 1, clientX: 120 });
    const amplitudes = (cmds: Command[]) => cmds.map((c) => c.op === 'setInterpolation' && c.interpolation.type === 'elastic' && c.interpolation.amplitude);
    expect(applied.map(amplitudes)).toEqual([[1.1, 2.1], [1.2, 2.2], [1.2, 2.2]]);
    expect(state[9]).toEqual(elastic(1.2));
    expect(state[12]).toEqual(elastic(2.2));
  });

  it('mixed_types_show_no_param_fields', () => {
    setup([9, 12], elastic(1), { type: 'spring', mass: 1, stiffness: 100, damping: 10 });
    expect((screen.getByRole('combobox', { name: 'Interpolation' }) as HTMLSelectElement).value).toBe('');
    expect(screen.getByRole('option', { name: 'Mixed' })).toBeTruthy();
    expect(screen.queryAllByRole('textbox')).toEqual([]);
    cleanup();
    setup([9, 12], ease, { type: 'linear' });
    expect(screen.queryByLabelText('Curve')).toBeNull();
    expect(screen.getByRole('button', { name: 'Ease' })).toBeTruthy(); // presets still apply to all
  });

  it('hidden_without_a_segment', () => {
    const { view } = setup([10]);
    expect(view.container.innerHTML).toBe('');
  });
});
