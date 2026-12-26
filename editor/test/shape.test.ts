import { describe, expect, it } from 'vitest';
import type { Command, Rect } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { dragRect, lineObject, ShapeTool, type DrawKind } from '../src/tools/shape';

const p = (x: number, y: number) => ({ x, y, shift: false, alt: false, mod: false, down: true });

/** Records begin/apply/commit/rollback in order; apply creates id 7 in artboard 1. */
function setup(board = true, targets: Rect[] = [], kind: DrawKind = 'rect') {
  const calls: unknown[][] = [];
  const core = {
    artboard: () => (board ? { id: 1, name: 'A', width: 400, height: 300 } : null),
    apply: (cmds: Command[]) => (calls.push(['apply', cmds]), [7]),
    begin: () => void calls.push(['begin']),
    commit: () => void calls.push(['commit']),
    rollback: () => void calls.push(['rollback']),
    snapTargets: () => targets,
  };
  const ui = createStore<UiState>({ ...initialUi, tool: 'rect', camera: { x: 0, y: 0, zoom: 2 } });
  return { calls, ui, tool: new ShapeTool(core, ui, kind) };
}

const add = (rect: Rect) => ['apply', [{ op: 'addShape', parentId: 1, kind: 'rect', rect }]];

describe('dragRect', () => {
  it('drag_rect_squares_and_centers', () => {
    const none = { square: false, fromCenter: false };
    expect(dragRect([10, 10], [110, 60], { square: true, fromCenter: false })).toEqual([10, 10, 100, 100]);
    expect(dragRect([10, 10], [-90, 60], { square: true, fromCenter: false })).toEqual([-90, 10, 100, 100]);
    expect(dragRect([50, 50], [80, 60], { square: false, fromCenter: true })).toEqual([20, 40, 60, 20]);
    expect(dragRect([50, 50], [80, 60], { square: true, fromCenter: true })).toEqual([20, 20, 60, 60]);
    expect(dragRect([10, 10], [0, 5], none)).toEqual([0, 5, 10, 5]);
  });
});

describe('ShapeTool', () => {
  it('drag_creates_in_one_transaction', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.move(p(60, 40));
    t.tool.move(p(220, 120));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], add([10, 10, 20, 10]), ['rollback'], ['begin'], add([10, 10, 100, 50]), ['commit']]);
    expect(t.ui.get().selection).toEqual([7]);
    expect(t.ui.get().tool).toBe('select');
  });

  it('click_creates_a_100_square', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.up();
    expect(t.calls).toEqual([add([10, 10, 100, 100])]);
    expect(t.ui.get().selection).toEqual([7]);
    expect(t.ui.get().tool).toBe('select');
  });

  it('escape_cancels_the_drag', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.move(p(60, 40));
    expect(t.tool.key({ key: 'Escape', code: 'Escape', shift: false, alt: false, mod: false })).toBe(true);
    t.tool.up(); // the pointer-up after Esc creates nothing
    expect(t.calls).toEqual([['begin'], add([10, 10, 20, 10]), ['rollback']]);
    expect(t.ui.get().tool).toBe('rect');
    expect(t.ui.get().selection).toEqual([]);
  });

  it('shift_and_alt_reach_the_tool', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.move({ ...p(220, 120), shift: true, alt: true });
    expect(t.calls).toEqual([['begin'], add([-90, -90, 200, 200])]);
  });

  it('cancel_rolls_back_an_open_drag', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.move(p(60, 40));
    t.tool.cancel();
    t.tool.up();
    expect(t.calls).toEqual([['begin'], add([10, 10, 20, 10]), ['rollback']]);
    expect(t.ui.get().tool).toBe('rect');
  });

  it('no_artboard_calls_nothing', () => {
    const t = setup(false);
    t.tool.down(p(20, 20));
    t.tool.move(p(60, 40));
    t.tool.up();
    expect(t.calls).toEqual([]);
    expect(t.ui.get().tool).toBe('rect');
  });

  it('creation_snaps_to_pixels', () => {
    const t = setup();
    t.tool.down(p(21, 21));
    t.tool.move(p(221, 121));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], add([11, 11, 100, 50]), ['commit']]);
  });

  it('shift_square_keeps_only_the_dominant_axis_guide', () => {
    let lines = 0;
    const ctx = new Proxy({}, { get: (_, k) => (k === 'moveTo' ? () => lines++ : () => undefined), set: () => true });
    for (const [shift, want] of [[false, 2], [true, 1]] as const) {
      const t = setup(true, [[0, 0, 400, 300]]);
      t.tool.down(p(21, 21));
      t.tool.move({ ...p(398, 298), shift }); // (199, 149): x snaps to 200, y to 150; x is the dominant axis
      lines = 0;
      t.tool.overlay(ctx as CanvasRenderingContext2D, t.ui.get().camera);
      expect(lines).toBe(want);
    }
  });

  it('a_drag_back_to_zero_area_creates_nothing', () => {
    const t = setup();
    t.tool.down(p(20, 20));
    t.tool.move(p(60, 40));
    t.tool.move(p(60, 20)); // zero height
    t.tool.move(p(20, 20)); // back at the start
    t.tool.up();
    expect(t.calls).toEqual([['begin'], add([10, 10, 20, 10]), ['rollback']]);
    expect(t.ui.get().tool).toBe('rect');
    expect(t.ui.get().selection).toEqual([]);
  });
});

describe('line and arrow', () => {
  const line = (from: [number, number], to: [number, number], arrow = false) =>
    ['apply', [{ op: 'create', object: lineObject(1, from, to, arrow) }]];

  it('stores_the_points_around_the_middle', () => {
    expect(lineObject(1, [10, 20], [50, 20], false)).toEqual({
      type: 'Shape', parentId: 1, props: { name: 'Line', x: 30, y: 20 },
      children: [
        { type: 'PointsPath', children: [{ type: 'Vertex', props: { x: -20, y: 0 } }, { type: 'Vertex', props: { x: 20, y: 0 } }] },
        { type: 'Stroke', props: { thickness: 2, cap: 'round', join: 'round' }, children: [{ type: 'SolidColor', props: { color: '#FF000000' } }] },
      ],
    });
  });

  it('the_arrow_head_points_along_the_line_and_shrinks_with_a_short_one', () => {
    const head = (to: [number, number]) => (lineObject(1, [0, 0], to, true).children![1].children ?? []).map((v) => [v.props!.x, v.props!.y] as [number, number]);
    const [left, tip, right] = head([100, 0]);
    expect(tip).toEqual([50, 0]);
    expect(left[0]).toBeCloseTo(right[0]);
    expect(left[0]).toBeLessThan(50);
    expect(left[1]).toBeCloseTo(-right[1]);
    const short = head([10, 0]);
    expect(5 - short[0][0]).toBeLessThan(5); // less than half the line
  });

  it('a_drag_draws_and_a_click_drops_a_100_line', () => {
    const t = setup(true, [], 'line');
    t.tool.down(p(20, 20));
    t.tool.move(p(220, 120));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], line([10, 10], [110, 60]), ['commit']]);
    expect(t.ui.get()).toMatchObject({ selection: [7], tool: 'select' });
    const c = setup(true, [], 'arrow');
    c.tool.down(p(20, 20));
    c.tool.up();
    expect(c.calls).toEqual([line([10, 10], [110, 10], true)]);
  });

  it('shift_keeps_45_degree_steps_and_alt_draws_from_the_center', () => {
    const t = setup(true, [], 'line');
    t.tool.down(p(20, 20));
    t.tool.move({ ...p(220, 40), shift: true }); // 10 over 100: flat
    expect(t.calls.at(-1)).toEqual(line([10, 10], [110, 10]));
    t.tool.move({ ...p(220, 200), shift: true }); // 90 over 100: diagonal
    const [, [cmd]] = t.calls.at(-1) as [string, [{ object: ReturnType<typeof lineObject> }]];
    expect(cmd.object.props).toMatchObject({ x: 57.5, y: 57.5 });
    t.tool.move({ ...p(60, 20), alt: true });
    expect(t.calls.at(-1)).toEqual(line([-10, 10], [30, 10]));
  });

  it('a_drag_back_to_the_start_creates_nothing', () => {
    const t = setup(true, [], 'line');
    t.tool.down(p(20, 20));
    t.tool.move(p(220, 120));
    t.tool.move(p(20, 20));
    t.tool.up();
    expect(t.calls.at(-1)).toEqual(['rollback']);
    expect(t.ui.get().selection).toEqual([]);
  });
});
