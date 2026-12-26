// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { applyMotion, MOTIONS } from '../src/panels/motion-presets';
import { MotionPanel } from '../src/panels/MotionPanel';
import { createStore, type Store } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

let core: EditorCore;
let ui: Store<UiState>;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
  ui = createStore(initialUi);
});
afterEach(() => {
  cleanup();
  core.free();
});

const board = () => core.tree()!.id;
const addRect = (x = 100) => core.apply([{ op: 'addShape', parentId: board(), kind: 'rect', rect: [x, 100, 80, 60] }])[0]!;
const motion = (id: string) => MOTIONS.find((m) => m.id === id)!;
const settings = (id: string) => ({ duration: motion(id).duration, strength: 1, stagger: 0 });

it('makes an animation for the preset, selects it and undoes both in one step', () => {
  const id = addRect();
  const before = core.exportBinary().join();
  applyMotion(core, ui, [id], motion('popIn'), settings('popIn'));
  const [anim] = core.animations();
  expect(anim).toMatchObject({ name: 'Animation 1', duration: 1, loop: 'oneShot' });
  expect(new Set(anim!.properties.map((p) => p.objectId))).toEqual(new Set([id]));
  expect(ui.get()).toMatchObject({ mode: 'animate', tab: 'timeline', animation: anim!.id, time: 0, playing: true });
  core.undo();
  expect(core.exportBinary().join()).toBe(before);
});

it('starts at the playhead and lengthens an animation that is too short', () => {
  const id = addRect();
  const [anim] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  ui.set({ mode: 'animate', animation: anim!, time: 0.8 });
  applyMotion(core, ui, [id], motion('shake'), { ...settings('shake'), duration: 0.5 });
  const [after] = core.animations();
  expect(after!.duration).toBeCloseTo(1.3, 5);
  const times = after!.properties.flatMap((p) => p.keyframes.map((k) => k.time));
  expect(Math.min(...times)).toBeCloseTo(0.8, 5);
  expect(ui.get().time).toBe(0.8);
});

it('loops a new animation for a preset that repeats', () => {
  applyMotion(core, ui, [addRect()], motion('breathe'), settings('breathe'));
  expect(core.animations()[0]).toMatchObject({ loop: 'loop', duration: 2.4 });
});

it('does not read every shape of a big layer just to show the buttons, but still checks it on a press', () => {
  const group = core.apply([{ op: 'create', object: { type: 'Group', parentId: board(), children: Array.from({ length: 200 }, () => ({ type: 'Shape' })) } }])[0]!;
  const shape = vi.spyOn(core, 'shape');
  render(<MotionPanel core={core} ui={ui} selection={[group]} revision={0} edit={makeEdit(ui, () => {})} />);
  expect(shape).not.toHaveBeenCalled();
  expect(() => applyMotion(core, ui, [group], motion('drawOn'), settings('drawOn'))).toThrow('Add a stroke');
});

it('leaves the document alone when a preset does not fit the layer', () => {
  const [rect] = core.apply([{ op: 'addShape', parentId: board(), kind: 'rect', rect: [0, 0, 10, 10] }]);
  const before = core.exportBinary().join();
  // A rectangle without a stroke has no line to draw on.
  expect(() => applyMotion(core, ui, [rect!], motion('drawOn'), settings('drawOn'))).toThrow('Add a stroke');
  expect(core.exportBinary().join()).toBe(before);
  expect(core.animations()).toEqual([]);
});

it('runs every preset on a layer or a pair that fits it', () => {
  const pen = (x: number, sides: number) => core.apply([{
    op: 'addPath', parentId: board(), closed: true,
    vertices: Array.from({ length: sides }, (_, i) => ({ x: x + 20 * Math.cos(i), y: 50 + 20 * Math.sin(i) })),
  }])[0]!;
  for (const m of MOTIONS) {
    const ids = m.needs === 'paths' ? [pen(100, 3), pen(100, 5)] : m.needs === 'pair' ? [addRect(), addRect(200)] : [addRect()];
    if (m.needs === 'stroke') core.apply([{ op: 'create', object: { type: 'Stroke', parentId: ids[0]!, children: [{ type: 'SolidColor', props: { color: '#FF000000' } }] } }]);
    if (m.needs === 'pair' || m.needs === 'moving') applyMotion(core, ui, [ids[0]!], motion('shake'), settings('shake'));
    else ui.set({ animation: null });
    const keys = () => core.animations().flatMap((a) => a.properties.flatMap((p) => p.keyframes)).length;
    const before = keys();
    applyMotion(core, ui, ids, m, settings(m.id));
    expect(keys(), m.id).toBeGreaterThan(before);
  }
});

it('applies a preset from the panel and says why one cannot run', () => {
  const id = addRect();
  render(<MotionPanel core={core} ui={ui} selection={[id]} revision={core.docRevision} edit={makeEdit(ui, () => {})} />);
  expect(screen.getByRole('button', { name: 'Follow' })).toHaveProperty('disabled', true);
  expect(screen.getByRole('button', { name: 'Follow' }).title).toContain('two layers');
  fireEvent.click(screen.getByRole('button', { name: 'Fade in' }));
  expect(core.animations()[0]!.properties[0]!.key).toBe('opacity');
});

it('blurs a moving layer by its speed and replaces the blur on a second press', () => {
  const [id, still] = [addRect(), addRect(250)];
  expect(() => applyMotion(core, ui, [id], motion('motionBlur'), settings('motionBlur'))).toThrow('Animate the position first');
  const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  core.apply([0, 1].map((time) => ({ op: 'setKeyframe' as const, animationId: animation!, id, key: 'x', time, value: 100 + 200 * time })));
  ui.set({ mode: 'animate', animation: animation! });
  expect(() => applyMotion(core, ui, [id, still], motion('motionBlur'), settings('motionBlur'))).toThrow('Animate the position first');
  applyMotion(core, ui, [id], motion('motionBlur'), settings('motionBlur'));
  applyMotion(core, ui, [id], motion('motionBlur'), { ...settings('motionBlur'), strength: 2 });
  expect(core.effects(id)).toHaveLength(1);
  const blur = core.animations()[0]!.properties.filter((p) => p.key === 'blurRadius');
  expect(blur).toHaveLength(1);
  expect(Math.max(...blur[0]!.keyframes.map((k) => Number(k.value)))).toBeCloseTo(8, 1); // 200 px/s × 0.02 × 2
  expect(core.animations()[0]!.duration).toBe(1);
});

it('keeps a blur the user animated by hand', () => {
  const id = addRect();
  const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
  const [blur] = core.apply([{ op: 'create', object: { type: 'LayerBlur', parentId: id } }]);
  core.apply([0, 1].flatMap((time) => [
    { op: 'setKeyframe' as const, animationId: animation!, id, key: 'x', time, value: 200 * time },
    { op: 'setKeyframe' as const, animationId: animation!, id: blur!, key: 'blurRadius', time, value: 5 * time },
  ]));
  ui.set({ mode: 'animate', animation: animation! });
  const before = core.exportBinary().join();
  expect(() => applyMotion(core, ui, [id], motion('motionBlur'), settings('motionBlur'))).toThrow('already has an animated blur');
  expect(core.exportBinary().join()).toBe(before);
});
