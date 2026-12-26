import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { createStore, type Store } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { SelectTool } from '../src/tools/select';

let core: EditorCore;
let ui: Store<UiState>;
let tool: SelectTool;
let id: number;
let animation: number;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
  id = core.apply([{ op: 'addShape', parentId: core.tree()!.id, kind: 'rect', rect: [80, 80, 40, 40] }])[0]!;
  animation = core.apply([{ op: 'addAnimation', duration: 1 }])[0]!;
  ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation, selection: [id] });
  tool = new SelectTool(core, ui);
});
afterEach(() => core.free());

const p = (x: number, y: number) => ({ x, y, shift: false, alt: false, mod: false, down: true });
const drag = (from: [number, number], to: [number, number]) => {
  tool.down(p(...from));
  tool.move(p(...to));
  tool.up();
};
const keyX = (values: [number, number][]) => core.apply(values.map(([time, value]) => ({ op: 'setKeyframe', animationId: animation, id, key: 'x', time, value })));
const places = () => core.motionPath(animation, id, 2).keyframes.map((k) => [k.time, Math.round(k.x), Math.round(k.y)]);

it('drags_a_key_of_the_path_without_moving_the_other_keys_or_the_playhead', () => {
  const y = Math.round(core.motionPath(animation, id, 2).samples[0].y);
  keyX([[0, 100], [1, 300]]);
  core.setPose({ animation, time: 0 });
  drag([300, y], [320, y + 60]);
  expect(places()).toEqual([[0, 100, y], [1, 320, y + 60]]);
  expect(ui.get().time).toBe(0);
  core.undo();
  expect(places()).toEqual([[0, 100, y], [1, 300, y]]);
  expect(core.animations()[0].properties).toHaveLength(1);
});

it('drags_the_path_between_keys_to_make_one_and_a_click_goes_to_the_key', () => {
  const y = Math.round(core.motionPath(animation, id, 2).samples[0].y);
  keyX([[0, 100], [1, 300]]);
  core.setPose({ animation, time: 0 });
  const dot = core.motionPath(animation, id, 32).samples[16];
  drag([dot.x, dot.y], [dot.x, dot.y - 50]);
  expect(places()).toEqual([[0, 100, y], [expect.closeTo(dot.time), Math.round(dot.x), y - 50], [1, 300, y]]);
  tool.down(p(300, y));
  tool.up();
  expect(ui.get().time).toBe(1);
});

it('leaves_the_path_alone_while_playing_or_locked_and_escape_puts_it_back', () => {
  const y = Math.round(core.motionPath(animation, id, 2).samples[0].y);
  keyX([[0, 100], [1, 300]]);
  core.setPose({ animation, time: 0 });
  ui.set({ locked: [id] });
  drag([300, y], [320, y]);
  ui.set({ locked: [], playing: true });
  drag([300, y], [320, y]);
  ui.set({ playing: false, selection: [id] });
  tool.down(p(300, y));
  tool.move(p(340, y));
  tool.key({ key: 'Escape', code: 'Escape', shift: false, alt: false, mod: false });
  expect(places()).toEqual([[0, 100, y], [1, 300, y]]);
});

it('moves_the_layer_at_the_playhead_when_a_key_of_another_time_lies_under_its_center', () => {
  const y = Math.round(core.motionPath(animation, id, 2).samples[0].y);
  keyX([[0, 100], [0.5, 300], [1, 100]]);
  core.setPose({ animation, time: 1 });
  ui.set({ time: 1 });
  drag([100, y], [140, y]);
  expect(places().filter(([, x]) => x !== 300)).toEqual([[0, 100, y], [1, 140, y]]);
  expect(ui.get().time).toBe(1);
});
