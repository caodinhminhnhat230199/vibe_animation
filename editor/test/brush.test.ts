import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { defaultBrush, initialUi, type UiState } from '../src/store/ui';
import { BrushTool, simplify } from '../src/tools/brush';

const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const p = (x: number, y: number, pressure?: number) => ({ x, y, shift: false, alt: false, mod: false, down: true, ...(pressure !== undefined && { pressure }) });
const key = (k: string) => ({ key: k, code: '', shift: false, alt: false, mod: false });

describe('BrushTool', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    core?.free();
    core = undefined;
  });

  async function setup(brush: Partial<typeof defaultBrush> = {}) {
    const c = (core = await EditorCore.create(wasm));
    const ui = createStore<UiState>({ ...initialUi, tool: 'brush', brush: { ...defaultBrush, ...brush } });
    const tool = new BrushTool(c, ui);
    const draw = (points: [number, number, number?][]) => {
      tool.down(p(...points[0]));
      points.slice(1).forEach((at) => tool.move(p(...at)));
      tool.up();
    };
    return { core: c, ui, tool, draw };
  }

  it('keeps_drawing_and_makes_each_stroke_one_undo_step', async () => {
    const { core, ui, draw } = await setup();
    draw([[20, 20], [60, 80], [120, 40], [200, 90]]);
    draw([[20, 200], [200, 210]]);
    expect(core.tree()!.children.map((n) => n.name)).toEqual(['Brush', 'Brush']);
    expect(ui.get().tool).toBe('brush');
    expect(ui.get().selection).toEqual([core.tree()!.children[1].id]);
    const [x, y, w] = core.bounds([core.tree()!.children[0].id])!.aabb;
    expect([x, y].every((v) => v > 10 && v < 30)).toBe(true);
    expect(w).toBeGreaterThan(160);
    core.undo();
    expect(core.tree()!.children).toHaveLength(1);
  });

  it('a_shake_that_ends_where_it_began_leaves_a_dot', async () => {
    const { core, ui, draw } = await setup();
    draw([[50, 50], [50.4, 50], [50, 50]]);
    expect(core.tree()!.children).toHaveLength(1);
    expect(ui.get().status).toBe(initialUi.status);
  });

  it('a_click_leaves_a_dot_and_escape_drops_the_stroke', async () => {
    const { core, tool, draw } = await setup({ kind: 'marker' });
    draw([[50, 50]]);
    expect(core.tree()!.children).toHaveLength(1);
    tool.down(p(10, 10));
    tool.move(p(90, 90));
    expect(tool.key(key('Escape'))).toBe(true);
    tool.up();
    expect(core.tree()!.children).toHaveLength(1);
  });

  it('takes_a_long_scribble_with_pressure', async () => {
    const { core, ui, draw } = await setup();
    draw(Array.from({ length: 6000 }, (_, i) => [200 + 150 * Math.sin(i / 7), 200 + 150 * Math.cos(i / 11), (i % 10) / 10]));
    expect(ui.get().status).toBe('');
    expect(core.tree()!.children).toHaveLength(1);
  });

  it('fills_a_closed_stroke_only_when_asked', async () => {
    const ring: [number, number][] = Array.from({ length: 41 }, (_, i) => [200 + 80 * Math.cos(i * Math.PI / 20), 200 + 80 * Math.sin(i * Math.PI / 20)]);
    const shapes = (c: EditorCore) => c.queryNodes({ typeName: 'Shape' }).length;
    const plain = await setup();
    plain.draw(ring);
    expect(shapes(plain.core)).toBe(1);
    plain.core.free();
    const filled = await setup({ fill: '#ff0000' });
    filled.draw(ring);
    expect(shapes(filled.core)).toBe(2);
    filled.draw([[10, 10], [90, 20]]); // open: no inside to fill
    expect(shapes(filled.core)).toBe(3);
  });

  it('shimmer_reuses_one_animation_and_brackets_change_the_width', async () => {
    const { core, ui, tool, draw } = await setup({ boil: true });
    draw([[20, 20], [200, 90]]);
    draw([[20, 60], [200, 130]]);
    expect(core.animations()).toHaveLength(1);
    expect(ui.get().animation).toBe(core.animations()[0].id);
    expect(tool.key(key(']'))).toBe(true);
    expect(ui.get().brush!.width).toBeGreaterThan(defaultBrush.width);
  });

  it('simplify_keeps_corners_within_the_limit', () => {
    const line = Array.from({ length: 50 }, (_, i): [number, number, number] => [i, 0, 1]);
    expect(simplify([...line, [49, 40, 1]], 0.5, 128)).toEqual([[0, 0, 1], [49, 0, 1], [49, 40, 1]]);
    const noise = Array.from({ length: 5000 }, (_, i): [number, number, number] => [i, (i * 7919) % 100, 1]);
    expect(simplify(noise, 0.5, 128).length).toBeLessThanOrEqual(128);
  });
});
