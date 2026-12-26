import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { EyedropperTool } from '../src/tools/eyedropper';
import { lineObject } from '../src/tools/shape';

const groups = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/groups.vbie.json')));
const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const p = (x: number, y: number) => ({ x, y, shift: false, alt: false, mod: false, down: true });

describe('EyedropperTool', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    core?.free();
    core = undefined;
  });

  async function setup(selection: number[]) {
    const c = (core = await EditorCore.create(wasm));
    c.open(groups);
    const ui = createStore<UiState>({ ...initialUi, tool: 'eyedropper', selection });
    const tool = new EyedropperTool(c, ui, () => '#12AB34');
    const click = (x: number, y: number) => (tool.down(), tool.up(p(x, y)));
    return { core: c, ui, tool, click };
  }

  it('gives_the_color_to_every_selected_layer_in_one_step', async () => {
    const { core, ui, click } = await setup([9, 13]);
    const text = core.apply([{ op: 'addText', parentId: 1, rect: [0, 0, 80, 20], text: 'Hi' }])[0];
    const line = core.apply([{ op: 'create', object: lineObject(1, [0, 0], [50, 0], false) }])[0];
    ui.set({ selection: [9, 13, text, line, 2] });
    click(50, 50);
    expect([9, 13].map((id) => core.shape(id).fills[0].paint)).toMatchObject([{ color: '#FF12AB34' }, { color: '#FF12AB34' }]);
    expect(core.text(text).runs[0].color).toBe('#FF12AB34');
    expect(core.shape(line).strokes[0].paint).toMatchObject({ color: '#FF12AB34' }); // no fill: the stroke
    expect(ui.get()).toMatchObject({ tool: 'select', status: 'Picked #12AB34' });
    core.undo();
    expect(core.shape(9).fills[0].paint).toMatchObject({ color: '#FFE03131' });
    expect(core.shape(13).fills[0].paint).toMatchObject({ color: '#FF2F9E44' });
  });

  it('picks_nothing_outside_the_artboard_and_escape_leaves', async () => {
    const { core, ui, tool, click } = await setup([9]);
    click(-5, 50);
    click(50, 401);
    expect(core.canUndo).toBe(false);
    expect(ui.get().tool).toBe('eyedropper');
    expect(tool.cursor(p(-5, 50))).toBe('crosshair');
    expect(tool.cursor(p(5, 50))).toContain('12AB34');
    expect(tool.key({ key: 'Escape', code: 'Escape', shift: false, alt: false, mod: false })).toBe(true);
    expect(ui.get().tool).toBe('select');
  });

  it('only_names_the_color_when_no_layer_takes_it', async () => {
    const { core, ui, click } = await setup([]);
    click(50, 50);
    expect(core.canUndo).toBe(false);
    expect(ui.get().status).toBe('Picked #12AB34. No selected layer has a solid color to change');
  });
});
