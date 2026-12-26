// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { defaultRepeat, repeatLayer, RepeatPanel } from '../src/panels/RepeatPanel';
import { createStore, type Store } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

let core: EditorCore;
let ui: Store<UiState>;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(`${__dirname}/../src/wasm/vbie_editor_wasm_bg.wasm`));
  ui = createStore(initialUi);
});
afterEach(() => {
  cleanup();
  core.free();
});
const rect = () => core.apply([{ op: 'addShape', parentId: core.tree()!.id, kind: 'rect', rect: [20, 30, 40, 20] }])[0]!;

it('makes_a_grid_with_the_gap_between_copies_in_one_undo_step', () => {
  const id = rect();
  repeatLayer(core, ui, id, { ...defaultRepeat, layout: 'grid', count: 6, columns: 3, gap: [10, 5] });
  const ids = ui.get().selection;
  expect(ids).toHaveLength(6);
  expect(ids.map((i) => core.bounds([i])!.aabb.slice(0, 2).map(Math.round))).toEqual([[20, 30], [70, 30], [120, 30], [20, 55], [70, 55], [120, 55]]);
  core.undo();
  expect(core.tree()!.children).toHaveLength(1);
});

it('sends_the_motion_through_the_copies_and_lengthens_the_animation', () => {
  const id = rect();
  const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  core.apply([0, 1].map((time) => ({ op: 'setKeyframe' as const, animationId: animation!, id, key: 'opacity', time, value: time })));
  ui.set({ mode: 'animate', animation: animation! });
  repeatLayer(core, ui, id, { ...defaultRepeat, layout: 'line', count: 3, delay: 0.25 });
  const [after] = core.animations();
  expect(after!.duration).toBeCloseTo(1.5);
  expect(after!.properties.map((p) => p.keyframes[0]!.time)).toEqual([0, 0.25, 0.5]);
});

it('shows_only_for_one_layer_and_runs_from_the_button', () => {
  const id = rect();
  const props = { core, ui, revision: 0, edit: makeEdit(ui, () => undefined) };
  const view = render(<RepeatPanel {...props} selection={[]} />);
  expect(view.container.innerHTML).toBe('');
  view.rerender(<RepeatPanel {...props} selection={[id]} />);
  fireEvent.click(screen.getByText('Repeat 8×'));
  expect(core.tree()!.children).toHaveLength(8);
});

it('refuses_a_layer_that_moves_in_an_animation_it_does_not_copy', () => {
  const id = rect();
  const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  core.apply([0, 1].map((time) => ({ op: 'setKeyframe' as const, animationId: animation!, id, key: 'x', time, value: 100 * time })));
  const before = core.exportBinary().join();
  expect(() => repeatLayer(core, ui, id, defaultRepeat)).toThrow('Group it first');
  expect(core.exportBinary().join()).toBe(before);
  ui.set({ mode: 'animate', animation: animation! });
  repeatLayer(core, ui, id, defaultRepeat);
  expect(core.tree()!.children).toHaveLength(8);
});
