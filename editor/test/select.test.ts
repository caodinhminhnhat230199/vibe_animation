import { describe, expect, it } from 'vitest';
import { rotateMatrix } from '../src/tools/handles';
import { pruneSelection, watchEditing } from '../src/app/selection';
import { EditorError, type Bounds, type Command, type PathInfo, type Rect, type TreeNode } from '../src/core/types';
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
    targets: [] as Rect[],
    info: { world: null, paths: [] } as PathInfo,
    hitTest: () => fake.hit,
    path: () => fake.info,
    inRect: (r: Rect) => (rects.push(r), fake.found),
    bounds: () => fake.box,
    snapTargets: () => fake.targets,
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

const B0: Bounds = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };

/** A 2D context that only counts `moveTo` calls: one per guide or box line drawn. */
let lines = 0;
const ctx = new Proxy({}, { get: (_, k) => (k === 'moveTo' ? () => lines++ : () => undefined), set: () => true });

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

  it('a_failing_apply_keeps_the_last_valid_pose', () => {
    const t = setup();
    t.fake.hit = [2];
    const apply = t.fake.apply;
    t.tool.down(p(10, 10));
    t.tool.move(p(20, 10));
    t.fake.apply = (cmds: Command[]) => {
      if ((cmds[0] as { matrix: number[] }).matrix[4] === 10) throw new EditorError('nonFinite', 'x');
      return apply(cmds);
    };
    t.tool.move(p(30, 10));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], transform([2], 5, 0), ['rollback'], ['begin'], transform([2], 5, 0), ['commit']]);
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

  it('a_rejected_nudge_reports_in_the_status', () => {
    const t = setup([2]);
    t.fake.apply = () => {
      throw new EditorError('unknownId', 'gone');
    };
    expect(t.tool.key(key('ArrowRight'))).toBe(true);
    expect(t.ui.get().status).toBe('gone');
  });

  it('escape_clears_the_selection_when_idle', () => {
    const t = setup([2]);
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.sel()).toEqual([]);
    expect(t.tool.key(key('Escape'))).toBe(false);
  });

  it('resize_handle_drag_scales_the_selection', () => {
    const t = setup([2]);
    t.fake.box = B0;
    expect(t.tool.cursor(p(300, 130, {}, false))).toBe('nwse-resize');
    expect(t.tool.cursor(p(200, 80, {}, false))).toBe('move');
    t.tool.down(p(300, 130));
    t.tool.move(p(500, 230));
    expect(t.calls).toEqual([['begin'], ['apply', [{ op: 'transform', ids: [2], matrix: [2, 0, 0, 2, -50, -15] }]]]);
  });

  it('a_down_without_up_rolls_back_first', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(20, 10));
    t.tool.down(p(40, 40));
    expect(t.calls).toEqual([['begin'], transform([2], 5, 0), ['rollback']]);
    t.tool.move(p(50, 40));
    expect(t.calls.slice(3)).toEqual([['begin'], transform([2], 5, 0)]);
  });

  it('escape_key_mid_drag_rolls_back', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(20, 10));
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.calls).toEqual([['begin'], transform([2], 5, 0), ['rollback']]);
    expect(t.sel()).toEqual([2]);
  });

  it('escape_restores_the_selection_before_a_marquee', () => {
    const t = setup([3]);
    t.tool.down(p(0, 0));
    t.tool.move(p(100, 60));
    expect(t.sel()).toEqual([7]);
    t.tool.cancel();
    expect(t.sel()).toEqual([3]);
    expect(t.tool.marquee).toBeNull();
  });

  it('shift_or_mod_inside_the_box_picks_through_hit_test', () => {
    const t = setup([2, 8]);
    t.fake.box = B0;
    t.fake.hit = [8];
    t.click(200, 80, { shift: true });
    expect(t.sel()).toEqual([2]);
    t.fake.hit = [4, 3, 2];
    t.click(200, 80, { mod: true });
    expect(t.sel()).toEqual([4]);
  });

  it('shift_click_on_a_selected_object_deselects_it', () => {
    const t = setup([8]);
    t.fake.hit = [8];
    t.tool.down(p(10, 10, { shift: true }));
    t.tool.move(p(11, 10, { shift: true }));
    t.tool.up();
    expect(t.sel()).toEqual([]);
    expect(t.calls).toEqual([]);
  });

  it('shift_drag_on_a_selected_object_moves_it_axis_locked', () => {
    const t = setup([2, 8]);
    t.fake.hit = [8];
    t.tool.down(p(10, 10, { shift: true }));
    t.tool.move(p(30, 14, { shift: true }));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], transform([2, 8], 10, 0), ['commit']]);
    expect(t.sel()).toEqual([2, 8]);
  });

  it('rotate_drag_turns_about_the_center', () => {
    const t = setup([2]);
    t.fake.box = B0;
    expect(t.tool.cursor(p(90, 20, {}, false))).toBe('grab'); // artboard (45, 10): 7 units off the nw corner
    t.tool.down(p(90, 20));
    t.tool.move(p(200, 0));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], ['apply', [{ op: 'transform', ids: [2], matrix: rotateMatrix(B0.obb.corners, [45, 10], [100, 0], false) }]], ['commit']]);
  });

  it('click_inside_a_nested_multi_selection_narrows_to_the_selected_node', () => {
    const t = setup([3, 9]);
    t.fake.box = B0;
    t.fake.hit = [4, 3, 2];
    t.click(200, 80);
    expect(t.sel()).toEqual([3]);
  });

  it('editing_ends_on_a_tool_switch_or_another_selection', () => {
    const ui = createStore<UiState>({ ...initialUi, selection: [2], editing: 2 });
    const stop = watchEditing(ui);
    ui.set({ camera: { x: 5, y: 0, zoom: 1 } });
    expect(ui.get().editing).toBe(2);
    ui.set({ tool: 'rect' });
    expect(ui.get().editing).toBeNull();
    ui.set({ tool: 'select', editing: 2 });
    expect(ui.get().editing).toBe(2);
    ui.set({ selection: [8] }); // a Layers panel click
    expect(ui.get().editing).toBeNull();
    stop();
  });

  it('undo_prunes_selection', () => {
    const ui = createStore<UiState>({ ...initialUi, selection: [2, 14] });
    const tree: TreeNode = { id: 1, type: 'Artboard', name: 'A', children: [{ id: 2, type: 'Shape', name: 'B', children: [] }] };
    pruneSelection(ui, { tree: () => tree });
    expect(ui.get().selection).toEqual([2]);
    pruneSelection(ui, { tree: () => null });
    expect(ui.get().selection).toEqual([]);
  });

  it('click_inside_a_multi_selection_narrows', () => {
    const t = setup([2, 8]);
    t.fake.box = B0;
    t.fake.hit = [8];
    t.click(200, 80);
    expect(t.sel()).toEqual([8]);
    expect(t.calls).toEqual([]);
  });

  it('shift_drag_locks_to_one_axis', () => {
    const t = setup();
    t.fake.hit = [2];
    t.tool.down(p(10, 10));
    t.tool.move(p(30, 14, { shift: true }));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], transform([2], 10, 0), ['commit']]);
  });

  it('double_click_goes_one_level_deeper_or_edits_the_path', () => {
    const t = setup([2]);
    t.fake.hit = [4, 3, 2];
    t.tool.dblclick(p(10, 10));
    expect(t.sel()).toEqual([3]);
    expect(t.ui.get().editing).toBeNull();
    const leaf = setup([4]);
    leaf.fake.hit = [4, 3, 2];
    leaf.fake.info = { world: [1, 0, 0, 1, 0, 0], paths: [{ id: 5, closed: false, vertices: [] }] };
    leaf.tool.dblclick(p(10, 10));
    expect(leaf.ui.get().editing).toBe(4);
    expect(leaf.sel()).toEqual([4]);
  });

  it('move_snaps_and_mod_disables', () => {
    for (const mod of [false, true]) {
      const t = setup([2]);
      t.ui.set({ camera: { x: 0, y: 0, zoom: 1 } });
      t.fake.box = B0;
      t.fake.targets = [[0, 0, 400, 400]];
      t.tool.down(p(60, 20, { mod }));
      t.tool.move(p(64.4, 20, { mod }));
      t.tool.up();
      const [, [cmd]] = t.calls.at(-2) as [string, { matrix: number[] }[]];
      [1, 0, 0, 1, mod ? 4.4 : 4, 0].forEach((v, i) => expect(cmd.matrix[i]).toBeCloseTo(v, 9));
    }
  });

  it('guides_show_during_a_snapping_drag_only', () => {
    const camera = { x: 0, y: 0, zoom: 1 };
    const guides = (t: ReturnType<typeof setup>) => { // moveTo calls: the selection box's, plus one per guide
      lines = 0;
      t.tool.overlay(ctx as CanvasRenderingContext2D, camera);
      return lines;
    };
    const drag = (shift: boolean, end: 'up' | 'cancel') => {
      const t = setup([2]);
      t.ui.set({ camera });
      t.fake.box = B0;
      t.fake.targets = [[0, 0, 400, 400]];
      const base = guides(t);
      t.tool.down(p(60, 20, { shift }));
      t.tool.move(p(108.5, shift ? 80 : 20, { shift })); // x1 lands at 198.5, 1.5 from the artboard center
      const during = guides(t) - base;
      t.tool[end]();
      return [during, guides(t) - base];
    };
    expect(drag(false, 'up')).toEqual([1, 0]);
    expect(drag(false, 'cancel')).toEqual([1, 0]);
    expect(drag(true, 'up')).toEqual([0, 0]); // ⇧ holds x still (the drag is mostly vertical): no x guide
  });

  it('a_shift_corner_resize_guides_only_its_dominant_axis', () => {
    const count = (shift: boolean) => {
      const t = setup([2]);
      t.ui.set({ camera: { x: 0, y: 0, zoom: 1 } });
      t.fake.box = B0;
      t.fake.targets = [[0, 0, 400, 400], [0, 0, 198, 99]];
      lines = 0;
      t.tool.overlay(ctx as CanvasRenderingContext2D, t.ui.get().camera);
      const base = lines;
      t.tool.down(p(151, 66, { shift })); // 1 px off the se handle at (150, 65)
      t.tool.move(p(200, 100.5, { shift })); // the corner at (199, 99.5): x snaps to 200, y to 99; y scales more
      lines = 0;
      t.tool.overlay(ctx as CanvasRenderingContext2D, t.ui.get().camera);
      return lines - base;
    };
    expect([count(false), count(true)]).toEqual([2, 1]);
  });

  it('resize_snaps_the_grabbed_edge', () => {
    for (const mod of [false, true]) {
      const t = setup([2]);
      t.ui.set({ camera: { x: 0, y: 0, zoom: 1 } });
      t.fake.box = B0;
      t.fake.targets = [[0, 0, 400, 400], [200, 0, 50, 50]];
      t.tool.down(p(151, 40, { mod })); // 1 px right of the e handle at (150, 40)
      t.tool.move(p(199, 40, { mod })); // the edge lands at 198, 2 px from the target's x0
      t.tool.up();
      const [, [cmd]] = t.calls.at(-2) as [string, { matrix: number[] }[]];
      (mod ? [1.48, 0, 0, 1, -24, 0] : [1.5, 0, 0, 1, -25, 0]).forEach((v, i) => expect(cmd.matrix[i]).toBeCloseTo(v, 9));
    }
  });

  it('locked_node_ignored_by_canvas_hit_test', () => {
    const t = setup();
    t.ui.set({ locked: [2] });
    t.fake.hit = [4, 2]; // leaf 4 inside locked group 2
    t.click(20, 20);
    expect(t.sel()).toEqual([]);
    // Locked selected node cannot be nudged or dragged.
    t.ui.set({ selection: [2] });
    t.fake.box = B0;
    expect(t.tool.key({ key: 'ArrowRight', code: 'ArrowRight', shift: false, alt: false, mod: false })).toBe(true);
    expect(t.calls).toEqual([]);
  });
});
