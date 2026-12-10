import { describe, expect, it } from 'vitest';
import type { Command, Rect } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { dragRect, ShapeTool } from '../src/tools/shape';

const p = (x: number, y: number) => ({ x, y, shift: false, alt: false, mod: false, down: true });

/** Records begin/apply/commit/rollback in order; apply creates id 7 in artboard 1. */
function setup(board = true, targets: Rect[] = []) {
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
  return { calls, ui, tool: new ShapeTool(core, ui, 'rect') };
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
