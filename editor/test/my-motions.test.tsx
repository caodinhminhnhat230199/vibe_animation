// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { loadMotions, myMotions, saveMotions } from '../src/core/my-motions';
import { applyMyMotion, applySavedMotion } from '../src/panels/motion-presets';
import { MyMotions } from '../src/panels/MyMotions';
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
  saveMotions([]);
  core.free();
});

const settings = { duration: null, strength: 1, stagger: 0 };
const rect = (x: number) => core.apply([{ op: 'addShape', parentId: core.tree()!.id, kind: 'rect', rect: [x, 50, 40, 40] }])[0]!;
const base = (id: number, key: string) => Number(core.baseProps([id])[key].value);

it('saves_a_layers_movement_and_plays_it_from_another_layers_own_place', () => {
  const [a, b] = [rect(20), rect(200)];
  core.apply([{ op: 'set', id: b, key: 'scaleX', value: 2 }]);
  const [animation] = core.apply([{ op: 'addAnimation', duration: 2 }]);
  const key = (k: string, time: number, value: number) => ({ op: 'setKeyframe' as const, animationId: animation!, id: a, key: k, time, value, interpolation: { type: 'hold' as const } });
  core.apply([key('x', 0.5, base(a, 'x')), key('x', 1, base(a, 'x') + 30), key('scaleX', 0.5, 1), key('scaleX', 1, 1.5)]);
  ui.set({ animation: animation!, mode: 'animate' });
  render(<MyMotions core={core} ui={ui} selection={[a]} edit={makeEdit(ui, () => undefined)} settings={settings} />);
  fireEvent.click(screen.getByText('+ Save'));
  fireEvent.change(screen.getByLabelText('Motion name'), { target: { value: 'Jump' } });
  fireEvent.click(screen.getByText('Save'));
  expect(loadMotions()).toEqual(myMotions.get().list);
  const [saved] = loadMotions();
  expect(saved).toMatchObject({ name: 'Jump', duration: 0.5, loops: false });

  ui.set({ time: 1.8 });
  applyMyMotion(core, ui, [b], saved!, { ...settings, strength: 2, duration: 1 });
  const [after] = core.animations();
  expect(after!.duration).toBeCloseTo(2.8);
  const track = (k: string) => after!.properties.find((p) => p.objectId === b && p.key === k)!.keyframes;
  expect(track('x').map((k) => [k.time, k.value])).toEqual([[expect.closeTo(1.8), expect.closeTo(base(b, 'x'))], [expect.closeTo(2.8), expect.closeTo(base(b, 'x') + 60)]]);
  expect(track('scaleX').map((k) => k.value)).toEqual([2, expect.closeTo(4)]);
  expect(track('x')[0]!.interpolation.type).toBe('hold');
  core.undo();
  expect(core.animations()[0]!.duration).toBe(2);
});

it('skips_damaged_saved_motions', () => {
  const good = { id: 'a', name: 'ok', duration: 1, loops: true, tracks: [{ key: 'x', mode: 'add', keys: [{ time: 0, value: 1, interpolation: { type: 'linear' } }] }] };
  const bad = [null, { ...good, duration: -1 }, { ...good, tracks: [{ key: 'color', keys: [] }] }, { ...good, tracks: [{ key: 'x', keys: [{ time: 5, value: 1, interpolation: { type: 'linear' } }] }] },
    { ...good, tracks: [{ key: 'x', keys: [{ time: 0, value: 'x', interpolation: { type: 'linear' } }] }] }];
  localStorage.setItem('vbie.my-motions', JSON.stringify([...bad, good]));
  expect(loadMotions()).toEqual([good]);
  localStorage.setItem('vbie.my-motions', '{');
  expect(loadMotions()).toEqual([]);
});

it('applies_a_saved_motion_for_the_agent_in_one_undo_step_and_refuses_what_it_cannot_do', () => {
  const [a, b] = [rect(20), rect(200)];
  const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  const linear = { type: 'linear' as const };
  const motion = { id: 'm', name: 'Jump', duration: 0.5, loops: false,
    tracks: [{ key: 'y', mode: 'add' as const, keys: [{ time: 0, value: 0, interpolation: linear }, { time: 0.5, value: -30, interpolation: linear }] }] };
  const before = core.exportBinary();
  expect(applySavedMotion(core, [motion], { name: 'Jump', ids: [a, b], animationId: animation, startTime: 0.5, duration: 1, strength: 2, stagger: 0.25 }))
    .toEqual({ animationId: animation, duration: 1.75 });
  const [after] = core.animations();
  expect(after!.duration).toBeCloseTo(1.75);
  const last = after!.properties.find((p) => p.objectId === b)!.keyframes.at(-1)!;
  expect([last.time, last.value]).toEqual([expect.closeTo(1.75), expect.closeTo(base(b, 'y') - 60)]);
  core.undo();
  expect(core.exportBinary()).toEqual(before);
  const good = { name: 'Jump', ids: [a], animationId: animation };
  for (const bad of [{ name: 'Fly' }, { ids: [] }, { ids: 'a' }, { ids: [9999] }, { animationId: a }, { strength: 99 }, { duration: 0 }, { startTime: '1' }, { stagger: -1 }]) {
    expect(() => applySavedMotion(core, [motion], { ...good, ...bad })).toThrow();
  }
  const long = { ...motion, tracks: [{ ...motion.tracks[0]!, keys: Array.from({ length: 600 }, (_, i) => ({ time: i / 1200, value: i, interpolation: linear })) }] };
  expect(() => applySavedMotion(core, [long], { ...good, ids: [a, b, rect(1), rect(2)] })).toThrow('fewer layers');
  core.undo();
  core.undo();
  expect(core.exportBinary()).toEqual(before);
  // A layer inside another one of them moves with it, once.
  const [group] = core.apply([{ op: 'group', ids: [a] }]);
  applySavedMotion(core, [motion], { ...good, ids: [a, group!] });
  expect(core.animations()[0]!.properties.map((p) => p.objectId)).toEqual([group]);
});
