import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { arrangeActions } from '../src/app/arrange';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { lineObject } from '../src/tools/shape';

const groups = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/groups.vbie.json')));
const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));

describe('arrange actions', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    core?.free();
    core = undefined;
  });

  async function setup(selection: number[], over: Partial<UiState> = {}) {
    const c = (core = await EditorCore.create(wasm));
    c.open(groups);
    const ui = createStore<UiState>({ ...initialUi, selection, ...over });
    const order = () => c.tree()!.children.map((n) => n.id);
    return { core: c, ui, order, act: arrangeActions(c, ui, makeEdit(ui, () => undefined)) };
  }

  it('select_all_takes_the_siblings_of_the_selection_without_locked_and_hidden_layers', async () => {
    const top = await setup([]);
    top.act.selectAll();
    expect(top.ui.get().selection).toEqual([2, 8, 17, 22, 26]);
    top.core.free();

    const locked = await setup([], { locked: [17] });
    locked.core.apply([{ op: 'set', id: 22, key: 'opacity', value: 0 }]);
    locked.act.selectAll();
    expect(locked.ui.get().selection).toEqual([2, 8, 26]);
    locked.core.free();

    const inside = await setup([9]);
    inside.act.selectAll();
    expect(inside.ui.get().selection).toEqual([9, 13]);
    inside.core.free();

    const across = await setup([9, 22]); // two parents: the whole artboard
    across.act.selectAll();
    expect(across.ui.get().selection).toEqual([2, 8, 17, 22, 26]);
  });

  it('front_and_back_keep_the_order_among_the_moved_layers', async () => {
    const { core, act, order, ui } = await setup([17, 2]);
    act.bringToFront();
    expect(order()).toEqual([8, 22, 26, 2, 17]);
    expect(ui.get().selection).toEqual([17, 2]);
    core.undo(); // one step
    expect(order()).toEqual([2, 8, 17, 22, 26]);
    ui.set({ selection: [26, 17] });
    act.sendToBack();
    expect(order()).toEqual([17, 26, 2, 8, 22]);
  });

  it('forward_and_backward_move_each_layer_one_slot', async () => {
    const { core, act, order, ui } = await setup([2, 17]);
    act.bringForward();
    expect(order()).toEqual([8, 2, 22, 17, 26]);
    core.undo();
    expect(order()).toEqual([2, 8, 17, 22, 26]);
    ui.set({ selection: [22, 26] }); // already on top: nothing to do, no undo step
    act.bringForward();
    expect(core.canUndo).toBe(false);
    act.sendBackward();
    expect(order()).toEqual([2, 8, 22, 26, 17]);
  });

  it('orders_layers_of_several_parents_in_one_step', async () => {
    const { core, act, order } = await setup([9, 2]);
    act.bringToFront();
    expect(order()).toEqual([8, 17, 22, 26, 2]);
    expect(core.tree()!.children[0].children.map((n) => n.id)).toEqual([13, 9]);
    core.undo();
    expect(core.canUndo).toBe(false);
  });

  it('flip_mirrors_about_the_center_of_the_selection', async () => {
    const { core, act } = await setup([9, 13]);
    const x = (id: number) => core.bounds([id])!.aabb[0];
    const [box, red, green] = [core.bounds([9, 13])!.aabb, x(9), x(13)];
    act.flipHorizontal();
    expect(core.bounds([9, 13])!.aabb).toEqual(box);
    expect(x(9)).toBeCloseTo(green, 3); // swapped sides
    expect(x(13)).toBeCloseTo(red, 3);
    act.flipHorizontal(); // twice is where it was
    expect(x(9)).toBeCloseTo(red, 3);
    act.flipVertical();
    expect(x(9)).toBeCloseTo(red, 3);
    expect(Number(core.props([9]).scaleX.value) * Number(core.props([9]).scaleY.value)).toBeLessThan(0);
  });

  it('does_nothing_without_a_selection', async () => {
    const { core, act } = await setup([]);
    for (const run of [act.bringToFront, act.sendToBack, act.bringForward, act.sendBackward, act.flipHorizontal, act.flipVertical]) run();
    expect(core.canUndo).toBe(false);
  });
});

it('the_core_accepts_a_drawn_line_and_arrow', async () => {
  const c = await EditorCore.create(wasm);
  const ids = c.apply([
    { op: 'create', object: lineObject(1, [10, 10], [110, 10], false) }, { op: 'create', object: lineObject(1, [0, 0], [50, 50], true) },
  ]);
  expect(ids).toHaveLength(2);
  expect(c.path(ids[1]).paths.map((p) => p.vertices.length)).toEqual([2, 3]);
  expect(c.tree()!.children.map((n) => n.name)).toEqual(['Line', 'Arrow']);
  c.free();
});
