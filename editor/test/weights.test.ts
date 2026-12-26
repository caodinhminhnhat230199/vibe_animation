import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { createStore, type Store } from '../src/store/store';
import { defaultWeights, initialUi, type UiState } from '../src/store/ui';
import { WeightTool } from '../src/tools/weights';

let core: EditorCore;
let ui: Store<UiState>;
let tool: WeightTool;
let bones: number[];
let shape: number;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
  ui = createStore<UiState>({ ...initialUi, tool: 'weights' });
  tool = new WeightTool(core, ui);
  const board = core.tree()!.id;
  bones = [50, 110].map((x) => core.apply([{ op: 'addBone', parentId: board, x, y: 100, boneLength: 60 }])[0]!);
  shape = core.apply([{ op: 'addPath', parentId: board, closed: true, vertices: [{ x: 50, y: 90 }, { x: 170, y: 90 }, { x: 170, y: 110 }, { x: 50, y: 110 }] }])[0]!;
  core.apply([{ op: 'bindSkin', pathId: core.path(shape).paths[0]!.id, boneIds: bones }]);
});
afterEach(() => core.free());

const p = (x: number, y: number, alt = false) => ({ x, y, shift: false, alt, mod: false, down: true });
const share = (vertex: number, bone: number) => core.rig().skins[0]!.vertices[vertex]!.weights.find((w) => w.boneId === bone)?.weight ?? 0;

it('paints_the_chosen_bone_onto_the_vertices_under_the_brush_in_one_undo_step', () => {
  ui.set({ selection: [shape], weights: { ...defaultWeights, boneId: bones[1]!, strength: 1, radius: 30 } });
  const [near, far] = [share(0, bones[1]!), share(1, bones[1]!)];
  tool.down(p(50, 90));
  tool.move(p(50, 97));
  tool.up();
  expect(share(0, bones[1]!)).toBeGreaterThan(near + 0.3);
  expect(share(1, bones[1]!)).toBe(far); // outside the brush
  core.undo();
  expect(share(0, bones[1]!)).toBeCloseTo(near);
});

it('alt_takes_away_and_cancel_restores', () => {
  ui.set({ selection: [shape], weights: { ...defaultWeights, boneId: bones[0]!, strength: 1, radius: 30 } });
  const before = share(0, bones[0]!);
  tool.down(p(50, 90, true));
  expect(share(0, bones[0]!)).toBeLessThan(before);
  tool.cancel();
  expect(share(0, bones[0]!)).toBeCloseTo(before);
});

it('paints_where_the_vertex_is_drawn_and_selects_a_pressed_layer_first', () => {
  core.apply([{ op: 'set', id: bones[1]!, key: 'rotation', value: Math.PI / 2 }]);
  const skin = core.rig().skins[0]!;
  const [x, y] = core.skinPoints(skin.id)[1]!;
  expect(y).toBeGreaterThan(130); // the bent end is no longer at (170, 90)
  tool.down(p(300, 300));
  expect(ui.get().status).toContain('bound to bones');
  tool.down(p(60, 100));
  expect(ui.get().selection).toEqual([shape]);
  ui.set({ weights: { ...defaultWeights, boneId: bones[0]!, strength: 1, radius: 10 } });
  tool.down(p(x, y));
  tool.up();
  expect(share(1, bones[0]!)).toBeGreaterThan(0.4);
});

it('says_why_a_single_bone_cannot_lose_its_weight_and_leaves_no_undo_step', () => {
  const vertex = core.rig().skins[0]!.vertices[0]!.id;
  core.apply([{ op: 'setVertexWeights', vertexId: vertex, weights: [{ boneId: bones[0]!, weight: 1 }] }]);
  ui.set({ selection: [shape], status: '', weights: { ...defaultWeights, boneId: bones[0]!, mode: 'subtract', strength: 0.5, radius: 10 } });
  const before = core.docRevision;
  tool.down(p(50, 90));
  tool.up();
  expect(ui.get().status).toContain('second bone');
  expect(core.docRevision).toBe(before);
});
