// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { fill, lineCells, newSprite, paint, pixelArgs, removeColor, resize } from '../src/panels/pixel-model';
import { PixelDialog } from '../src/panels/PixelDialog';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const wasm = readFileSync(`${__dirname}/../src/wasm/vbie_editor_wasm_bg.wasm`);

describe('pixel model', () => {
  it('joins_a_fast_drag_and_mirrors_it', () => {
    expect(lineCells(4, 0, 15)).toEqual([0, 5, 10, 15]);
    expect([...paint(new Uint8Array(16), 4, [0, 5], 2, true)]).toEqual([2, 0, 0, 2, 0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
  });

  it('fills_one_area_without_leaking_around_the_edge', () => {
    const wall = Uint8Array.from([0, 1, 0, 0, 1, 0, 0, 1, 0]); // the middle column is a wall
    expect([...fill(wall, 3, 0, 2)]).toEqual([2, 1, 0, 2, 1, 0, 2, 1, 0]);
    expect(fill(wall, 3, 1, 1)).toBe(wall);
    expect(fill(new Uint8Array(64 * 64), 64, 0, 1).every((v) => v === 1)).toBe(true);
  });

  it('resizes_around_the_center_and_drops_a_color', () => {
    const dot = new Uint8Array(16);
    dot[5] = 1;
    expect(resize(resize(dot, 4, 8), 8, 4)).toEqual(dot);
    const s = { ...newSprite(), side: 2, frames: [Uint8Array.from([1, 2, 3, 0])] };
    const next = removeColor(s, 1);
    expect([...next.frames[0]]).toEqual([1, 0, 2, 0]);
    expect(next.palette).toHaveLength(s.palette.length - 1);
    expect(pixelArgs(next, [0, 0], 4)).toMatchObject({ rows: ['a.', 'b.'] });
  });
});

describe('PixelDialog', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    core?.free();
    core = undefined;
  });

  it('draws_two_frames_and_places_them_as_one_undo_step', async () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null); // no 2D canvas in jsdom
    const c = (core = await EditorCore.create(wasm));
    const ui = createStore<UiState>({ ...initialUi });
    const onClose = vi.fn();
    render(<PixelDialog core={c} ui={ui} edit={makeEdit(ui, () => undefined)} onClose={onClose} />);
    const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
    press('Place on the artboard');
    expect(screen.getByRole('alert').textContent).toBe('Draw something first.');
    const canvas = screen.getByLabelText(/^Drawing/);
    const at = (type: 'pointerDown' | 'pointerMove' | 'pointerUp', x: number, y: number) =>
      fireEvent(canvas, Object.assign(new MouseEvent(type.toLowerCase(), { bubbles: true, button: 0, buttons: type === 'pointerUp' ? 0 : 1, clientX: x, clientY: y }), { pointerId: 1 }));
    at('pointerDown', 10, 10);
    at('pointerMove', 200, 10);
    at('pointerUp', 200, 10);
    press('Add frame');
    press('Fill');
    press('Color 3, #e03131');
    at('pointerDown', 10, 300);
    press('Place on the artboard');
    expect(onClose).toHaveBeenCalledOnce();
    const [sprite] = c.tree()!.children;
    expect(sprite.children).toHaveLength(2);
    expect(c.animations()[0].duration).toBeCloseTo(2 / 8);
    expect(ui.get()).toMatchObject({ mode: 'animate', selection: [sprite.id], playing: true });
    c.undo();
    expect(c.tree()!.children).toEqual([]);
    expect(c.animations()).toEqual([]);
  });

  it('draws_with_the_keyboard_and_survives_undoing_a_new_color', async () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    const c = (core = await EditorCore.create(wasm));
    const ui = createStore<UiState>({ ...initialUi });
    render(<PixelDialog core={c} ui={ui} edit={makeEdit(ui, () => undefined)} onClose={() => undefined} />);
    const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));
    press('Clear');
    press('Add color');
    press('Undo');
    const colors = screen.getAllByRole('button', { name: /^Color / });
    expect(colors.at(-1)!.getAttribute('aria-pressed')).toBe('true');
    const canvas = screen.getByLabelText(/^Drawing/);
    canvas.focus();
    for (const key of [' ', 'ArrowRight', 'ArrowDown', ' ']) fireEvent.keyDown(canvas, { key });
    expect(canvas.getAttribute('aria-label')).toContain('column 2, row 2');
    press('Place on the artboard');
    const [x, y, w, h] = c.bounds([c.tree()!.children[0].id])!.aabb;
    expect(w).toBeCloseTo(h);
    expect([x, y].every(Number.isFinite)).toBe(true);
  });
});
