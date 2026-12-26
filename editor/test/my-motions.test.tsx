// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { loadMotions, myMotions, saveMotions } from '../src/core/my-motions';
import { applyMyMotion } from '../src/panels/motion-presets';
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
