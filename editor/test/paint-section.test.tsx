// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Command, ShapeInfo } from '../src/core/types';
import { LiveEdit } from '../src/panels/live';
import { newFill, swapPaint } from '../src/panels/paint';
import { PaintSection } from '../src/panels/PaintSection';

const INFO: ShapeInfo = {
  box: [-50, -25, 50, 25], geometry: [{ id: 3, type: 'Rect' }],
  fills: [{ id: 4, fillRule: 'nonzero', paint: { id: 5, type: 'SolidColor', color: '#FF3B5BDB' } }],
  strokes: [{ id: 9, thickness: 2, cap: 'butt', join: 'miter', miterLimit: 4, paint: { id: 10, type: 'SolidColor', color: '#FF000000' }, trim: null, dash: null }],
};

function setup(info = INFO) {
  const core = { apply: vi.fn((cmds: Command[]) => cmds.map(() => 0)), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
  const finish = vi.fn();
  const edit = (run: () => void) => (finish(), run());
  render(<PaintSection live={new LiveEdit(core)} edit={edit} info={info} shapeId={2} />);
  const type = (input: HTMLElement, text: string) => {
    fireEvent.change(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: 'Enter' });
  };
  return { core, finish, type };
}

const fill = () => screen.getByRole('group', { name: 'Fill 1' });
const stroke = () => screen.getByRole('group', { name: 'Stroke 1' });
const within = (el: HTMLElement) => ({
  button: (name: string) => el.querySelector<HTMLElement>(`button[aria-label="${name}"]`)!,
  field: (name: string) => el.querySelector<HTMLElement>(`[aria-label="${name}"]`)!,
});

describe('PaintSection', () => {
  afterEach(cleanup);

  it('add_and_remove_fill', () => {
    const { core, finish } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Add fill' }));
    expect(core.apply).toHaveBeenLastCalledWith([newFill(2)]);
    fireEvent.click(within(fill()).button('Remove'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 4 }]);
    expect(finish).toHaveBeenCalledTimes(2);
  });

  it('hex_commits_a_color', () => {
    const { core, type } = setup();
    type(within(fill()).field('Hex'), 'ff0000');
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 5, key: 'color', value: '#FFFF0000' }]);
    core.apply.mockClear();
    type(within(fill()).field('Hex'), 'zz');
    expect(core.apply).not.toHaveBeenCalled();
    expect(within(fill()).field('Hex')).toHaveProperty('value', '3B5BDB');
  });

  it('paint_type_swaps_in_one_apply', () => {
    const { core } = setup();
    const select = within(fill()).field('Paint type');
    select.focus();
    fireEvent.change(select, { target: { value: 'LinearGradient' } });
    expect(core.apply).toHaveBeenCalledOnce();
    expect(core.apply).toHaveBeenCalledWith(swapPaint(4, INFO.fills[0].paint, 'LinearGradient', [-50, -25, 50, 25]));
    expect(document.activeElement).not.toBe(select);
  });

  it('stroke_fields', () => {
    const { core, type } = setup();
    type(within(stroke()).field('Thickness'), '3');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 9, key: 'thickness', value: 3 }]);
    fireEvent.change(within(stroke()).field('Cap'), { target: { value: 'round' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 9, key: 'cap', value: 'round' }]);
    fireEvent.change(within(stroke()).field('Join'), { target: { value: 'bevel' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 9, key: 'join', value: 'bevel' }]);
  });

  it('alpha_sets_the_color_alpha', () => {
    const { core, type } = setup();
    type(within(fill()).field('Alpha'), '50');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#803B5BDB' }]);
  });

  it('swatch_drag_is_one_live_edit', () => {
    const { core, finish } = setup();
    const swatch = within(fill()).field('Color') as HTMLInputElement;
    for (const v of ['#ff0000', '#00ff00']) {
      swatch.value = v;
      swatch.dispatchEvent(new Event('input', { bubbles: true }));
    }
    swatch.dispatchEvent(new Event('change', { bubbles: true }));
    expect(core.begin).toHaveBeenCalledTimes(3);
    expect(core.rollback).toHaveBeenCalledTimes(2);
    expect(core.commit).toHaveBeenCalledOnce();
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#FF00FF00' }]);
    expect(finish).toHaveBeenCalled();
  });

  it('swatch_back_at_start_cancels', () => {
    const { core } = setup();
    const swatch = within(fill()).field('Color') as HTMLInputElement;
    swatch.value = '#ff0000';
    swatch.dispatchEvent(new Event('input', { bubbles: true }));
    swatch.value = '#3b5bdb';
    swatch.dispatchEvent(new Event('change', { bubbles: true }));
    expect(core.commit).not.toHaveBeenCalled();
    expect(core.rollback).toHaveBeenCalledOnce();
  });

  it('gradient_stops', () => {
    const grad: ShapeInfo = {
      ...INFO, strokes: [],
      fills: [{ id: 4, fillRule: 'nonzero', paint: {
        id: 6, type: 'LinearGradient', startX: -50, startY: 0, endX: 50, endY: 0,
        stops: [{ id: 7, position: 0, color: '#FF112233' }, { id: 8, position: 1, color: '#FF445566' }],
      } }],
    };
    const { core, type } = setup(grad);
    const s8 = screen.getByRole('group', { name: 'Stop 2' });
    type(within(s8).field('Position'), '40');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 8, key: 'position', value: 0.4 }]);
    fireEvent.click(within(s8).button('Remove stop'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 8 }]);
    fireEvent.click(screen.getByRole('button', { name: 'Add stop' }));
    expect(core.apply).toHaveBeenLastCalledWith([
      { op: 'create', object: { type: 'GradientStop', parentId: 6, props: { position: 0.5, color: '#FF445566' } } },
    ]);
  });
});
