// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import type { Pt2 } from '../src/core/types';
import { outlineOf, removePart, rigArgs, type Part } from '../src/panels/rig-parts';
import { RigDialog } from '../src/panels/RigDialog';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const source = vi.hoisted(() => ({ bytes: new Uint8Array() }));
vi.mock('../src/io/image', async (original) => ({ ...await original<object>(), imageBytes: async () => source.bytes }));

const part = (key: number, parent: number | null): Part => ({ key, name: `p${key}`, parent, joint: null, outline: [[0, 0], [10, 0], [10, 10]] });

describe('rig parts', () => {
  it('turns_a_drawn_loop_into_a_bounded_outline', () => {
    const loop = Array.from({ length: 900 }, (_, i): Pt2 => [100 + 120 * Math.cos(i / 143), 100 + 90 * Math.sin(i / 143) + (i % 7)]);
    const outline = outlineOf(loop, [200, 200])!;
    expect(outline.length).toBeLessThanOrEqual(64);
    expect(outline.flat().every((v) => v >= 0 && v <= 200)).toBe(true);
    expect(outlineOf([[5, 5], [5.5, 5], [5, 5.5]], [200, 200])).toBeNull();
  });

  it('keeps_the_tree_when_a_part_goes_and_sends_parents_by_index', () => {
    const left = removePart([part(3, null), part(5, 3), part(9, 5)], 5);
    expect(left.map((p) => [p.key, p.parent])).toEqual([[3, null], [9, 3]]);
    const args = rigArgs([left[0], { ...left[1], joint: [50, 250] }], [100, 200], [1, 2]);
    expect(args.parts[0]).not.toHaveProperty('parent');
    expect(args.parts[1]).toMatchObject({ parent: 0, pivot: [0.5, 1] });
  });
});

describe('RigDialog', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    core?.free();
    core = undefined;
  });

  it('cuts_outlined_parts_and_joins_them_with_bones_in_one_undo_step', async () => {
    const c = (core = await EditorCore.create(readFileSync(`${__dirname}/../src/wasm/vbie_editor_wasm_bg.wasm`)));
    // The picture: a body with a bar to its right, drawn and rendered by the core itself.
    const board = c.tree()!.id;
    const drawn = c.apply([
      { op: 'addShape', parentId: board, kind: 'rect', rect: [100, 100, 100, 200] },
      { op: 'addShape', parentId: board, kind: 'rect', rect: [200, 120, 150, 30] },
    ]);
    const png = c.callTool('render_frame', { width: 200, height: 200 });
    if (png.kind !== 'png') throw new Error('no picture');
    source.bytes = new Uint8Array(png.bytes);
    c.apply(drawn.map((id) => ({ op: 'delete' as const, id })));
    Object.assign(URL, { createObjectURL: () => 'blob:x', revokeObjectURL: () => undefined });
    const ui = createStore<UiState>({ ...initialUi });
    const onClose = vi.fn();
    render(<RigDialog core={c} ui={ui} edit={makeEdit(ui, () => undefined)} onClose={onClose} />);
    fireEvent.change(screen.getByLabelText('Picture'), { target: { files: [new File([source.bytes as BlobPart], 'hero.png', { type: 'image/png' })] } });
    let picture = await screen.findByLabelText('Picture to outline');
    const { width: w, height: h } = c.artboard()!;
    const k = Math.min(200 / w, 200 / h); // the frame is fitted into the picture
    const [ox, oy] = [(200 - w * k) / 2, (200 - h * k) / 2];
    const at = (type: string, [x, y]: Pt2) => fireEvent(picture, Object.assign(
      new MouseEvent(type, { bubbles: true, button: 0, buttons: type === 'pointerup' ? 0 : 1, clientX: ox + x * k, clientY: oy + y * k }), { pointerId: 1 }));
    const loop = (points: Pt2[]) => {
      at('pointerdown', points[0]);
      points.slice(1).forEach((p) => at('pointermove', p));
      at('pointerup', points.at(-1)!);
    };
    loop([[95, 95], [205, 95], [205, 305], [95, 305]]);
    loop([[200, 115], [355, 115], [355, 155], [200, 155]]);
    fireEvent.change(screen.getByLabelText('Name of part 2'), { target: { value: 'Right arm' } });
    fireEvent.click(screen.getAllByText('Set joint')[1]);
    fireEvent.keyDown(window, { key: 'Escape' }); // first ends the joint, then closes; the work is kept
    expect(screen.getAllByText('Set joint')).toHaveLength(2);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();
    onClose.mockClear();
    cleanup();
    render(<RigDialog core={c} ui={ui} edit={makeEdit(ui, () => undefined)} onClose={onClose} />);
    picture = await screen.findByLabelText('Picture to outline');
    fireEvent.click(screen.getAllByText('Set joint')[1]);
    at('pointerdown', [202, 135]);
    expect(screen.getByText('Move joint')).toBeTruthy();
    fireEvent.click(screen.getByText('Create character'));
    await waitFor(() => {
      expect(screen.queryByRole('alert')?.textContent).toBeUndefined();
      expect(onClose).toHaveBeenCalledOnce();
    });
    const { bones } = c.rig();
    const body = bones.find((b) => b.name === 'Body bone')!;
    expect(bones.find((b) => b.name === 'Right arm bone')!.parentId).toBe(body.id);
    expect(c.tree()!.children.map((n) => n.id)).toEqual(ui.get().selection);
    c.undo();
    expect(c.tree()!.children).toEqual([]);
  });
});
