import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { styleActions } from '../src/app/copy-style';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const groups = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/groups.vbie.json')));
const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));

describe('copy and paste style', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    core?.free();
    core = undefined;
  });

  async function setup() {
    const c = (core = await EditorCore.create(wasm));
    c.open(groups);
    const ui = createStore<UiState>({ ...initialUi });
    const act = styleActions(c, ui, makeEdit(ui, () => undefined));
    const paint = (from: number, to: number[]) => {
      ui.set({ selection: [from] });
      act.copyStyle();
      ui.set({ selection: to });
      act.pasteStyle();
    };
    return { core: c, ui, act, paint };
  }

  it('replaces_fills_strokes_and_effects_in_one_undo_step', async () => {
    const { core, paint } = await setup();
    const [stroke] = core.apply([{
      op: 'create', object: {
        type: 'Stroke', parentId: 9, props: { thickness: 5, cap: 'round' },
        children: [{ type: 'SolidColor', props: { color: '#FF00FF00' } }],
      },
    }]);
    expect(stroke).toBeDefined();
    core.apply([{ op: 'create', object: { type: 'DropShadow', parentId: 9, props: { blurRadius: 9 } } }]);
    core.apply([{ op: 'create', object: { type: 'LayerBlur', parentId: 13, props: { blurRadius: 3 } } }]);
    const before = JSON.stringify([core.shape(13), core.effects(13)]);
    paint(9, [13, 22]);
    for (const id of [13, 22]) {
      const s = core.shape(id);
      expect(s.fills.map((f) => f.paint)).toMatchObject([{ type: 'SolidColor', color: '#FFE03131' }]);
      expect(s.strokes).toMatchObject([{ thickness: 5, cap: 'round', paint: { color: '#FF00FF00' } }]);
      expect(core.effects(id)).toMatchObject([{ type: 'DropShadow', blurRadius: 9 }]);
      expect(s.geometry).toHaveLength(1); // the shape itself is untouched
    }
    core.undo();
    expect(JSON.stringify([core.shape(13), core.effects(13)])).toBe(before);
  });

  it('text_takes_and_gives_its_color', async () => {
    const { core, paint } = await setup();
    const [text] = core.apply([{ op: 'addText', parentId: 1, rect: [0, 0, 80, 20], text: 'Hi', color: '#FF112233' }]);
    paint(text, [9]);
    expect(core.shape(9).fills.map((f) => f.paint)).toMatchObject([{ type: 'SolidColor', color: '#FF112233' }]);
    paint(13, [text]);
    expect(core.text(text).runs[0].color).toBe('#FF2F9E44');
  });

  it('a_group_gives_and_takes_only_effects', async () => {
    const { core, paint } = await setup();
    core.apply([{ op: 'create', object: { type: 'OuterGlow', parentId: 8, props: { blurRadius: 4 } } }]);
    paint(8, [22]);
    expect(core.shape(22).fills.map((f) => f.paint)).toMatchObject([{ color: '#FFF59F00' }]); // kept
    expect(core.effects(22)).toMatchObject([{ type: 'OuterGlow' }]);
    paint(9, [8]);
    expect(core.effects(8)).toEqual([]);
  });

  it('copies_the_color_shown_at_the_playhead', async () => {
    const { core, ui, act, paint } = await setup();
    const color = core.shape(9).fills[0].paint!.id;
    const [animation] = core.apply([{ op: 'addAnimation', name: 'A', duration: 1 }]);
    core.setPose({ animation, time: 0 });
    core.apply([{ op: 'setKeyframe', animationId: animation, id: color, key: 'color', time: 0, value: '#FF0000FF' }]);
    expect(core.shape(9).fills[0].paint).toMatchObject({ color: '#FF0000FF' });
    paint(9, [13]);
    core.setPose(null);
    expect(core.shape(13).fills[0].paint).toMatchObject({ color: '#FF0000FF' });
    ui.set({ selection: [1] }); // the artboard
    act.copyStyle();
    expect(ui.get().status).toBe('Select a layer to copy its style');
  });

  it('pastes_nothing_before_a_copy_and_on_an_empty_selection', async () => {
    const { core, ui, act } = await setup();
    act.copyStyle();
    act.pasteStyle();
    expect(core.canUndo).toBe(false);
    ui.set({ selection: [9] });
    act.copyStyle();
    ui.set({ selection: [] });
    act.pasteStyle();
    expect(core.canUndo).toBe(false);
  });
});
