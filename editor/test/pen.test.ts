import { describe, expect, it } from 'vitest';
import type { Command, VertexIn } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { PenTool } from '../src/tools/pen';

const p = (x: number, y: number, down = true) => ({ x, y, shift: false, alt: false, mod: false, down });
const key = (k: string) => ({ key: k, code: k, shift: false, alt: false, mod: false });

/** Records begin/apply/commit/rollback in order; apply creates id 7 in artboard 1. Camera zoom 1 at 0, 0. */
function setup(board = true, zoom = 1) {
  const calls: unknown[][] = [];
  const core = {
    artboard: () => (board ? { id: 1, name: 'A', width: 400, height: 300 } : null),
    apply: (cmds: Command[]) => (calls.push(['apply', cmds]), [7]),
    begin: () => void calls.push(['begin']),
    commit: () => void calls.push(['commit']),
    rollback: () => void calls.push(['rollback']),
  };
  const ui = createStore<UiState>({ ...initialUi, tool: 'pen', camera: { x: 0, y: 0, zoom } });
  const tool = new PenTool(core, ui);
  const click = (x: number, y: number) => (tool.down(p(x, y)), tool.up());
  return { calls, ui, tool, click };
}

const path = (vertices: VertexIn[], closed = false) => ['apply', [{ op: 'addPath', parentId: 1, vertices, closed }]];
const lastApply = (calls: unknown[][]) => calls.filter((c) => c[0] === 'apply').at(-1);

describe('PenTool', () => {
  it('click_click_enter_makes_an_open_path', () => {
    const t = setup();
    t.click(10, 10);
    t.click(110, 10);
    expect(t.calls).toEqual([['begin'], path([{ x: 10, y: 10 }, { x: 110, y: 10 }])]);
    expect(t.tool.key(key('Enter'))).toBe(true);
    expect(t.calls.at(-1)).toEqual(['commit']);
    expect(t.ui.get().selection).toEqual([7]);
    expect(t.ui.get().tool).toBe('select');
  });

  it('drag_adds_mirrored_handles', () => {
    const t = setup();
    t.click(10, 10);
    t.tool.down(p(110, 10));
    t.tool.move(p(130, 30));
    t.tool.up();
    expect(lastApply(t.calls)).toEqual(path([{ x: 10, y: 10 }, { x: 110, y: 10, inX: -20, inY: -20, outX: 20, outY: 20 }]));
    expect(t.calls.filter((c) => c[0] === 'commit')).toEqual([]); // the session goes on
  });

  it('click_on_the_first_vertex_closes', () => {
    const t = setup();
    t.click(10, 10);
    t.click(110, 10);
    t.click(110, 60);
    t.click(12, 11);
    expect(t.calls.slice(-2)).toEqual([path([{ x: 10, y: 10 }, { x: 110, y: 10 }, { x: 110, y: 60 }], true), ['commit']]);
    expect(t.ui.get().selection).toEqual([7]);
    expect(t.ui.get().tool).toBe('select');
  });

  it('escape_with_one_vertex_creates_nothing', () => {
    const t = setup();
    t.click(10, 10);
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.calls).toEqual([]);
    expect(t.ui.get().tool).toBe('select');
    expect(t.tool.key(key('Escape'))).toBe(false); // no session left
  });

  it('finish_commits_an_open_session', () => {
    const t = setup();
    t.click(10, 10);
    t.click(110, 10);
    t.tool.finish();
    expect(t.calls.at(-1)).toEqual(['commit']);
    const n = t.calls.length;
    t.tool.finish();
    expect(t.calls.length).toBe(n);
  });

  it('finish_after_a_tool_switch_keeps_the_new_tool', () => {
    const t = setup();
    t.click(10, 10);
    t.click(110, 10);
    t.ui.set({ tool: 'rect' });
    t.tool.finish();
    expect(t.calls.at(-1)).toEqual(['commit']);
    expect(t.ui.get()).toMatchObject({ tool: 'rect', selection: [7] });
  });

  it('cancel_ends_only_the_drag', () => {
    const t = setup();
    t.click(10, 10);
    t.tool.down(p(110, 10));
    t.tool.cancel();
    t.tool.move(p(130, 30)); // a hover now, not a handle drag
    t.click(110, 60);
    expect(lastApply(t.calls)).toEqual(path([{ x: 10, y: 10 }, { x: 110, y: 10 }, { x: 110, y: 60 }]));
  });

  it('no_artboard_calls_nothing', () => {
    const t = setup(false);
    t.click(10, 10);
    t.click(110, 10);
    expect(t.tool.key(key('Enter'))).toBe(false);
    expect(t.calls).toEqual([]);
  });

  it('click_on_the_last_vertex_adds_nothing', () => {
    const t = setup();
    t.click(10, 10);
    t.click(11, 10); // a double-click
    expect(t.tool.key(key('Enter'))).toBe(true);
    expect(t.calls).toEqual([]);
    expect(t.ui.get().tool).toBe('select');
  });

  it('measures_screen_px_at_zoom_2', () => {
    const t = setup(true, 2);
    t.click(20, 20);
    t.click(220, 20);
    expect(lastApply(t.calls)).toEqual(path([{ x: 10, y: 10 }, { x: 110, y: 10 }]));
    t.tool.down(p(32, 20)); // 12 screen px (6 artboard px) from the first vertex: no close
    t.tool.move(p(72, 60)); // a 40 screen px drag
    t.tool.up();
    expect(lastApply(t.calls)).toEqual(
      path([{ x: 10, y: 10 }, { x: 110, y: 10 }, { x: 16, y: 10, inX: -20, inY: -20, outX: 20, outY: 20 }]),
    );
    expect(t.calls.filter((c) => c[0] === 'commit')).toEqual([]);
  });
});
