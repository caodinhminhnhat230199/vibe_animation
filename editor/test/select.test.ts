import { describe, expect, it } from 'vitest';
import { pruneSelection } from '../src/app/selection';
import type { Bounds, Command, Rect, TreeNode } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { SelectTool } from '../src/tools/select';

const p = (x: number, y: number, mods: { shift?: boolean; mod?: boolean; alt?: boolean } = {}, down = true) =>
  ({ x, y, shift: false, alt: false, mod: false, down, ...mods });
const key = (k: string, shift = false) => ({ key: k, code: k, shift, alt: false, mod: false });

/** Records begin/apply/commit/rollback in order; hit, inRect and bounds return what the test sets. */
function setup(selection: number[] = []) {
  const calls: unknown[][] = [];
  const rects: Rect[] = [];
  const fake = {
    hit: null as number[] | null,
    found: [7] as number[],
    box: null as Bounds | null,
    hitTest: () => fake.hit,
    inRect: (r: Rect) => (rects.push(r), fake.found),
    bounds: () => fake.box,
    apply: (cmds: Command[]) => (calls.push(['apply', cmds]), []),
    begin: () => void calls.push(['begin']),
    commit: () => void calls.push(['commit']),
    rollback: () => void calls.push(['rollback']),
  };
  const ui = createStore<UiState>({ ...initialUi, selection, camera: { x: 0, y: 0, zoom: 2 } });
  const tool = new SelectTool(fake, ui);
  const sel = () => ui.get().selection;
  const click = (x: number, y: number, mods = {}) => {
    tool.down(p(x, y, mods));
    tool.up();
  };
  return { calls, rects, fake, ui, tool, sel, click };
}

const transform = (ids: number[], tx: number, ty: number) =>
  ['apply', [{ op: 'transform', ids, matrix: [1, 0, 0, 1, tx, ty] }]];

describe('SelectTool', () => {
  it('click_selects_top_level_mod_selects_leaf_shift_toggles', () => {
    const t = setup();
    t.fake.hit = [4, 3, 2];
    t.click(10, 10);
    expect(t.sel()).toEqual([2]);
    t.click(10, 10, { mod: true });
    expect(t.sel()).toEqual([4]);
    t.ui.set({ selection: [2] });
    t.fake.hit = [8];
    t.click(10, 10, { shift: true });
    expect(t.sel()).toEqual([2, 8]);
    t.click(10, 10, { shift: true });
    expect(t.sel()).toEqual([2]);
    t.fake.hit = null;
    t.click(10, 10);
    expect(t.sel()).toEqual([]);
    expect(t.calls).toEqual([]);
  });

  it('drag_moves_as_one_transaction', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(20, 10));
    t.tool.move(p(30, 10));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], transform([2], 5, 0), ['rollback'], ['begin'], transform([2], 10, 0), ['commit']]);
  });

  it('small_moves_are_clicks', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(12, 10));
    t.tool.up();
    expect(t.calls).toEqual([]);
    expect(t.sel()).toEqual([2]);
  });

  it('marquee_selects_by_area', () => {
    const t = setup([3]);
    t.tool.down(p(0, 0));
    t.tool.move(p(100, 60));
    expect(t.rects).toEqual([[0, 0, 50, 30]]);
    expect(t.sel()).toEqual([7]);
    expect(t.tool.marquee).toEqual([0, 0, 100, 60]);
    t.tool.up();
    expect(t.tool.marquee).toBeNull();
    const shifted = setup([3]);
    shifted.tool.down(p(100, 60, { shift: true }));
    shifted.tool.move(p(0, 0, { shift: true }));
    expect(shifted.rects).toEqual([[0, 0, 50, 30]]);
    expect(shifted.sel()).toEqual([3, 7]);
  });

  it('escape_rolls_back_a_drag', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(20, 10));
    t.tool.cancel();
    t.tool.up();
    expect(t.calls).toEqual([['begin'], transform([2], 5, 0), ['rollback']]);
  });

  it('arrows_nudge', () => {
    const t = setup([2]);
    expect(t.tool.key(key('ArrowRight'))).toBe(true);
    expect(t.tool.key(key('ArrowUp', true))).toBe(true);
    expect(t.calls).toEqual([transform([2], 1, 0), transform([2], 0, -10)]);
    const empty = setup();
    expect(empty.tool.key(key('ArrowRight'))).toBe(false);
    expect(empty.calls).toEqual([]);
  });

  it('escape_clears_the_selection_when_idle', () => {
    const t = setup([2]);
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.sel()).toEqual([]);
    expect(t.tool.key(key('Escape'))).toBe(false);
  });

  it('resize_handle_drag_scales_the_selection', () => {
    const t = setup([2]);
    t.fake.box = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };
    expect(t.tool.cursor(p(300, 130, {}, false))).toBe('nwse-resize');
    expect(t.tool.cursor(p(200, 80, {}, false))).toBe('move');
    t.tool.down(p(300, 130));
    t.tool.move(p(500, 230));
    expect(t.calls).toEqual([['begin'], ['apply', [{ op: 'transform', ids: [2], matrix: [2, 0, 0, 2, -50, -15] }]]]);
  });

  it('undo_prunes_selection', () => {
    const ui = createStore<UiState>({ ...initialUi, selection: [2, 14] });
    const tree: TreeNode = { id: 1, type: 'Artboard', name: 'A', children: [{ id: 2, type: 'Shape', name: 'B', children: [] }] };
    pruneSelection(ui, { tree: () => tree });
    expect(ui.get().selection).toEqual([2]);
    pruneSelection(ui, { tree: () => null });
    expect(ui.get().selection).toEqual([]);
  });
});
