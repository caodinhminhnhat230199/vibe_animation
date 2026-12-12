// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AnimationInfo, Bounds, Command, PropInfo, ShapeInfo } from '../src/core/types';
import { DesignPanel, type DesignCore } from '../src/panels/DesignPanel';
import type { KeyContext } from '../src/panels/keys';

const B0: Bounds = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };
const info = (value: PropInfo['value'], mixed = false): PropInfo => ({ value, mixed, animated: false });

const linear = { type: 'linear' } as const;
// bounce.vbie.json's animation: the Box (2) keyed on y.
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [{ id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
    { id: 9, time: 0, value: 40, interpolation: linear }, { id: 10, time: 1, value: 160, interpolation: linear }] }],
};
const FILL: ShapeInfo['fills'] = [{ id: 4, index: 1, fillRule: 'nonzero', paint: { id: 5, type: 'SolidColor', color: '#FF3B5BDB' } }];

function setup(
  selection = [2], shapeProps: Record<string, PropInfo> = { opacity: info(1), blendMode: info('normal') },
  keys: KeyContext | null = null, fills: ShapeInfo['fills'] = [],
) {
  const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
  const core: DesignCore = {
    bounds: () => B0,
    props: (ids) => (ids[0] === 3 ? { cornerRadius: info(0) } : ids[0] === 5 ? { color: info('#FF3B5BDB') } : shapeProps),
    shape: (): ShapeInfo => ({ box: [0, 0, 100, 50], geometry: [{ id: 3, type: 'Rect' }], fills, strokes: [] }),
    apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn(),
  };
  const finish = vi.fn();
  const edit = (run: () => void) => (finish(), run());
  const { rerender } = render(<DesignPanel core={core} selection={selection} revision={0} edit={edit} keys={keys} />);
  const reselect = (ids: number[]) => rerender(<DesignPanel core={core} selection={ids} revision={1} edit={edit} keys={keys} />);
  const type = (name: string, text: string) => {
    const input = screen.getByRole('textbox', { name });
    fireEvent.change(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: 'Enter' });
  };
  return { apply, core, finish, type, reselect };
}

describe('DesignPanel', () => {
  afterEach(cleanup);

  it('typing_x_applies_a_transform', () => {
    const { apply, finish, type } = setup();
    type('X', '60');
    expect(apply).toHaveBeenCalledWith([{ op: 'transform', ids: [2], matrix: [1, 0, 0, 1, 10, 0] }]);
    expect(finish).toHaveBeenCalledOnce();
  });

  it('typing_w_sets_size', () => {
    const { apply, type } = setup();
    type('W', '120');
    expect(apply).toHaveBeenCalledWith([{ op: 'setSize', ids: [2], width: 120 }]);
  });

  it('opacity_and_radius_and_blend', () => {
    const { apply, type } = setup();
    type('Opacity', '50');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'opacity', value: 0.5 }]);
    type('Corner radius', '8');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 3, key: 'cornerRadius', value: 8 }]);
    fireEvent.change(screen.getByRole('combobox', { name: 'Blend' }), { target: { value: 'multiply' } });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'blendMode', value: 'multiply' }]);
  });

  it('multi_selection_shows_mixed_and_hides_radius', () => {
    const { apply, type } = setup([2, 5], { opacity: info(null, true), blendMode: info(null, true) });
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Opacity' }).placeholder).toBe('Mixed');
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Blend' }).value).toBe('');
    expect(screen.queryByRole('textbox', { name: 'Corner radius' })).toBeNull();
    type('Opacity', '20');
    expect(apply).toHaveBeenLastCalledWith([
      { op: 'set', id: 2, key: 'opacity', value: 0.2 }, { op: 'set', id: 5, key: 'opacity', value: 0.2 },
    ]);
  });

  it('a_group_has_no_blend_or_radius', () => {
    setup([2], { opacity: info(1) });
    expect(screen.queryByRole('combobox', { name: 'Blend' })).toBeNull();
    expect(screen.queryByRole('textbox', { name: 'Corner radius' })).toBeNull();
  });

  it('scrub_rebuilds_from_the_start_state', () => {
    const { apply, core } = setup();
    const label = screen.getByText('X');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 5, pointerId: 1, buttons: 1 });
    fireEvent.pointerMove(label, { clientX: 8, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label, { clientX: 8, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'transform', ids: [2], matrix: [1, 0, 0, 1, 8, 0] }]);
    expect(core.begin).toHaveBeenCalledTimes(3);
    expect(core.rollback).toHaveBeenCalledTimes(2);
    expect(core.commit).toHaveBeenCalledOnce();
  });

  it('a_scrub_keeps_its_targets_when_the_selection_changes', () => {
    const { apply, reselect } = setup();
    const label = screen.getByText('Opacity');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: -10, pointerId: 1, buttons: 1 });
    reselect([7]); // e.g. the first preview finished a pen session, which selected its path
    fireEvent.pointerUp(label, { clientX: -10, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'opacity', value: 0.9 }]);
  });

  it('a_mixed_opacity_scrub_moves_each_object_from_its_own_value', () => {
    const { apply, core } = setup([2, 5], { opacity: info(null, true) });
    const own: Record<number, number> = { 2: 0.05, 5: 0.5 };
    core.props = (ids) => (ids.length === 1 ? { opacity: info(own[ids[0]]) } : { opacity: info(null, true) });
    const label = screen.getByText('Opacity');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: -10, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label, { clientX: -10, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([
      { op: 'set', id: 2, key: 'opacity', value: 0 }, { op: 'set', id: 5, key: 'opacity', value: 0.4 },
    ]);
  });

  it('blend_select_gives_keys_back_after_a_pick', () => {
    setup();
    const select = screen.getByRole('combobox', { name: 'Blend' });
    select.focus();
    fireEvent.change(select, { target: { value: 'screen' } });
    expect(document.activeElement).not.toBe(select);
  });

  it('paint_section_only_for_one_shape', () => {
    setup();
    expect(screen.getByRole('button', { name: 'Add fill' })).toBeTruthy();
    cleanup();
    setup([2, 5]);
    expect(screen.queryByRole('button', { name: 'Add fill' })).toBeNull();
    cleanup();
    setup([2], { opacity: info(1) }); // a Group
    expect(screen.queryByRole('button', { name: 'Add fill' })).toBeNull();
  });

  it('key_toggles_in_animate_mode', () => {
    const props = { x: info(100), y: info(100), rotation: info(0), opacity: info(1), blendMode: info('normal') };
    const { apply, finish } = setup([2], props, { animation: BOUNCE, time: 0.5 });
    for (const key of ['x', 'y', 'rotation', 'opacity', 'cornerRadius']) {
      expect(screen.getByRole('button', { name: `Keyframe ${key}` })).toBeTruthy();
    }
    expect(screen.getByRole('button', { name: 'Keyframe y' }).className).toContain('key-animated');
    expect(screen.getByRole('button', { name: 'Keyframe x' }).className).toContain('key-none');
    expect(screen.queryByRole('button', { name: /Keyframe (w|h|width|height)$/i })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe x' }));
    expect(finish).toHaveBeenCalledOnce();
    expect(apply).toHaveBeenLastCalledWith([{ op: 'setKeyframe', animationId: 6, id: 2, key: 'x', time: 0.5, value: 100 }]);
  });

  it('a_key_at_the_playhead_toggles_off', () => {
    const { apply } = setup([2], { y: info(40), opacity: info(1) }, { animation: BOUNCE, time: 0 });
    const y = screen.getByRole('button', { name: 'Keyframe y' });
    expect(y.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(y);
    expect(apply).toHaveBeenLastCalledWith([{ op: 'deleteKeyframe', ids: [9] }]);
  });

  it('no_toggles_in_design_mode', () => {
    setup([2], { x: info(100), opacity: info(1), blendMode: info('normal') }, null, FILL);
    expect(screen.queryByRole('button', { name: /^Keyframe/ })).toBeNull();
  });

  it('paint_color_has_a_toggle', () => {
    const { apply } = setup([2], { opacity: info(1), blendMode: info('normal') }, { animation: BOUNCE, time: 0.5 }, FILL);
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe color' }));
    expect(apply).toHaveBeenLastCalledWith([{ op: 'setKeyframe', animationId: 6, id: 5, key: 'color', time: 0.5, value: '#FF3B5BDB' }]);
  });

  it('empty_selection_renders_nothing', () => {
    setup([]);
    expect(screen.queryByRole('textbox')).toBeNull();
  });
});
