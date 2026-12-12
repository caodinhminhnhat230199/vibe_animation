// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LiveEdit } from '../src/core/live';
import type { AnimationInfo, Command, Interpolation } from '../src/core/types';
import { GraphEditor } from '../src/panels/GraphEditor';

const ease = { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } as const;

/** bounce.vbie.json's animation, with the y segment's interpolation `first`. */
const bounce = (first: Interpolation = ease): AnimationInfo => ({
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [
    { id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: first }, { id: 10, time: 1, value: 160, interpolation: { type: 'linear' } }] },
    { id: 11, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'rotation', keyframes: [
      { id: 12, time: 0, value: 0, interpolation: ease }, { id: 13, time: 1, value: 3.14, interpolation: { type: 'linear' } }] },
  ],
});

/** The fake core records every call in order. */
function setup(keys: number[], first?: Interpolation) {
  const calls: unknown[] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => { calls.push(['apply', cmds]); return []; }),
    begin: () => void calls.push('begin'), commit: () => void calls.push('commit'), rollback: () => void calls.push('rollback'),
  };
  const live = new LiveEdit(core);
  const edit = (run: () => void) => run();
  const view = render(<GraphEditor anim={bounce(first)} keys={keys} live={live} edit={edit} />);
  const set = (ids: number[], interpolation: Interpolation) => [{ op: 'setInterpolation', ids, interpolation }];
  return { calls, core, view, set };
}

/** Curve space → client px (the SVG sits at 0, 0 in jsdom): x = 8 + 160·x, y = 8 + 160·(1 − y). */
const px = (x: number, y: number) => ({ clientX: 8 + 160 * x, clientY: 8 + 160 * (1 - y) });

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
    const typeIn = (name: string, text: string) => {
      const input = screen.getByRole('textbox', { name });
      fireEvent.focus(input);
      fireEvent.change(input, { target: { value: text } });
      fireEvent.keyDown(input, { key: 'Enter' });
    };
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

  it('hidden_without_a_segment', () => {
    const { view } = setup([10]);
    expect(view.container.innerHTML).toBe('');
  });
});
