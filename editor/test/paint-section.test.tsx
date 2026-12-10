// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Command, ShapeInfo } from '../src/core/types';
import { LiveEdit } from '../src/core/live';
import { newFill, newStroke, swapPaint } from '../src/panels/paint';
import { PaintSection } from '../src/panels/PaintSection';

const INFO: ShapeInfo = {
  box: [-50, -25, 50, 25], geometry: [{ id: 3, type: 'Rect' }],
  fills: [{ id: 4, fillRule: 'nonzero', index: 1, paint: { id: 5, type: 'SolidColor', color: '#FF3B5BDB' } }],
  strokes: [{
    id: 9, index: 2, thickness: 2, cap: 'butt', join: 'miter', miterLimit: 4,
    paint: { id: 10, type: 'SolidColor', color: '#FF000000' }, trim: null, dash: null,
  }],
};

function setup(info = INFO) {
  const core = { apply: vi.fn((cmds: Command[]) => cmds.map(() => 0)), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
  const finish = vi.fn();
  const edit = (run: () => void) => (finish(), run());
  const live = new LiveEdit(core);
  const { unmount } = render(<PaintSection live={live} edit={edit} info={info} shapeId={2} />);
  const type = (input: HTMLElement, text: string) => {
    fireEvent.change(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: 'Enter' });
  };
  return { core, finish, type, live, unmount };
}

const fill = () => screen.getByRole('group', { name: 'Fill 1' });
const stroke = () => screen.getByRole('group', { name: 'Stroke 1' });
const within = (el: HTMLElement) => ({
  button: (name: string) => el.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`)!,
  field: (name: string) => el.querySelector<HTMLInputElement>(`[aria-label="${name}"]`)!,
});
/** Picker moves: `input` events, as Chromium sends them while the picker is open. */
function drag(swatch: HTMLInputElement, ...values: string[]) {
  for (const v of values) {
    swatch.value = v;
    swatch.dispatchEvent(new Event('input', { bubbles: true }));
  }
}
const gradient = (stops: { id: number; position: number; color: string }[]): ShapeInfo => ({
  ...INFO, strokes: [],
  fills: [{ id: 4, fillRule: 'nonzero', index: 1, paint: { id: 6, type: 'LinearGradient', startX: -50, startY: 0, endX: 50, endY: 0, stops } }],
});

describe('PaintSection', () => {
  afterEach(cleanup);

  it('add_and_remove_fill', () => {
    const { core, finish } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Add fill' }));
    expect(core.apply).toHaveBeenLastCalledWith([newFill(2, 2)]); // below the first Stroke
    fireEvent.click(within(fill()).button('Remove'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 4 }]);
    expect(finish).toHaveBeenCalledTimes(2);
  });

  it('a_fill_without_strokes_goes_on_top', () => {
    const { core } = setup({ ...INFO, strokes: [] });
    fireEvent.click(screen.getByRole('button', { name: 'Add fill' }));
    expect(core.apply).toHaveBeenLastCalledWith([newFill(2)]);
  });

  it('add_and_remove_stroke', () => {
    const { core } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Add stroke' }));
    expect(core.apply).toHaveBeenLastCalledWith([newStroke(2)]);
    fireEvent.click(within(stroke()).button('Remove'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 9 }]);
  });

  it('hex_commits_a_color', () => {
    const { core, type } = setup();
    type(within(fill()).field('Hex'), 'ff0000');
    expect(core.apply).toHaveBeenCalledWith([{ op: 'set', id: 5, key: 'color', value: '#FFFF0000' }]);
    core.apply.mockClear();
    type(within(fill()).field('Hex'), 'zz');
    expect(core.apply).not.toHaveBeenCalled();
    expect(within(fill()).field('Hex')).toHaveProperty('value', '3B5BDB');
    type(within(fill()).field('Hex'), '00ff0080'); // #RRGGBBAA: AA is the alpha
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#8000FF00' }]);
  });

  it('hex_commits_on_blur_and_reverts_on_esc', () => {
    const { core } = setup();
    const hex = within(fill()).field('Hex');
    hex.focus();
    fireEvent.change(hex, { target: { value: '112233' } });
    fireEvent.keyDown(hex, { key: 'Escape' });
    expect(core.apply).not.toHaveBeenCalled();
    expect(hex.value).toBe('3B5BDB');
    hex.focus();
    fireEvent.change(hex, { target: { value: '112233' } });
    fireEvent.blur(hex);
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#FF112233' }]);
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
    for (const [name, value] of [['Cap', 'round'], ['Join', 'bevel']]) {
      const select = within(stroke()).field(name);
      select.focus();
      fireEvent.change(select, { target: { value } });
      expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 9, key: name.toLowerCase(), value }]);
      expect(document.activeElement).not.toBe(select); // the next letter key reaches the shortcuts
    }
  });

  it('a_paintless_stroke_gets_black', () => {
    const { core } = setup({ ...INFO, strokes: [{ ...INFO.strokes[0], paint: null }] });
    fireEvent.change(within(stroke()).field('Paint type'), { target: { value: 'SolidColor' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'create', object: { type: 'SolidColor', parentId: 9, props: { color: '#FF000000' } } }]);
  });

  it('alpha_sets_the_color_alpha', () => {
    const { core, type } = setup();
    type(within(fill()).field('Alpha'), '50');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#803B5BDB' }]);
  });

  it('swatch_drag_is_one_live_edit', () => {
    const { core, finish, live } = setup();
    const swatch = within(fill()).field('Color');
    swatch.focus();
    drag(swatch, '#ff0000', '#00ff00');
    swatch.dispatchEvent(new Event('change', { bubbles: true }));
    expect(document.activeElement).not.toBe(swatch); // a focused swatch would swallow the shortcuts
    expect(core.begin).toHaveBeenCalledTimes(3);
    expect(core.rollback).toHaveBeenCalledTimes(2);
    expect(core.commit).toHaveBeenCalledOnce();
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#FF00FF00' }]);
    expect(finish).toHaveBeenCalled();
    expect(live.open).toBe(false);
  });

  it('swatch_back_at_start_cancels', () => {
    const { core } = setup();
    const swatch = within(fill()).field('Color');
    swatch.focus();
    drag(swatch, '#ff0000');
    swatch.value = '#3b5bdb';
    swatch.dispatchEvent(new Event('change', { bubbles: true }));
    expect(document.activeElement).not.toBe(swatch);
    expect(core.commit).not.toHaveBeenCalled();
    expect(core.rollback).toHaveBeenCalledOnce();
  });

  it('a_drag_without_change_ends_on_blur_or_the_next_press_or_key', () => {
    const { core, live } = setup();
    const swatch = within(fill()).field('Color');
    drag(swatch, '#ff0000'); // Chromium: no `change` after Esc in the picker
    fireEvent.blur(swatch);
    expect(live.open).toBe(false);
    expect(core.commit).toHaveBeenCalledOnce();
    drag(swatch, '#00ff00');
    window.dispatchEvent(new Event('pointerdown'));
    expect(live.open).toBe(false);
    expect(core.commit).toHaveBeenCalledTimes(2);
    drag(swatch, '#3b5bdb', '#3b5bdb'); // back at the start color: cancelled
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', metaKey: true }));
    expect(live.open).toBe(false);
    expect(core.commit).toHaveBeenCalledTimes(2);
  });

  it('unmount_mid_drag_cancels', () => {
    const { core, live, unmount } = setup();
    drag(within(fill()).field('Color'), '#ff0000');
    unmount();
    expect(live.open).toBe(false);
    expect(core.rollback).toHaveBeenCalledOnce();
    expect(core.commit).not.toHaveBeenCalled();
  });

  it('a_swatch_edit_keeps_the_alpha_byte', () => {
    const { core } = setup({ ...INFO, fills: [{ ...INFO.fills[0], paint: { id: 5, type: 'SolidColor', color: '#033B5BDB' } }] });
    const swatch = within(fill()).field('Color');
    swatch.value = '#ff0000';
    swatch.dispatchEvent(new Event('change', { bubbles: true }));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 5, key: 'color', value: '#03FF0000' }]);
  });

  it('gradient_stops', () => {
    const { core, type } = setup(gradient([
      { id: 8, position: 1, color: '#FF445566' }, { id: 9, position: 0.123456, color: '#FF778899' }, { id: 7, position: 0, color: '#FF112233' },
    ]));
    // Listed in rendered order (by position), shown rounded.
    const positions = screen.getAllByRole('textbox', { name: 'Position' }).map((e) => (e as HTMLInputElement).value);
    expect(positions).toEqual(['0%', '12.35%', '100%']);
    const top = screen.getByRole('group', { name: 'Stop 3' });
    type(within(top).field('Position'), '100'); // unchanged: no commit
    expect(core.apply).not.toHaveBeenCalled();
    type(within(top).field('Position'), '40');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 8, key: 'position', value: 0.4 }]);
    fireEvent.click(screen.getByRole('button', { name: 'Add stop' })); // the color of the last stop by position
    expect(core.apply).toHaveBeenLastCalledWith([
      { op: 'create', object: { type: 'GradientStop', parentId: 6, props: { position: 0.5, color: '#FF445566' } } },
    ]);
    fireEvent.click(within(top).button('Remove stop'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 8 }]);
  });

  it('a_gradient_keeps_two_stops', () => {
    setup(gradient([{ id: 7, position: 0, color: '#FF112233' }, { id: 8, position: 1, color: '#FF445566' }]));
    for (const b of screen.getAllByRole('button', { name: 'Remove stop' })) expect(b).toHaveProperty('disabled', true);
  });
});
