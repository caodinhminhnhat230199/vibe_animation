import { describe, expect, it } from 'vitest';
import { EditorError, type Command, type PathInfo, type VertexInfo } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { VertexTool } from '../src/tools/vertex';

const p = (x: number, y: number, mods: { alt?: boolean } = {}, down = true) =>
  ({ x, y, shift: false, alt: false, mod: false, down, ...mods });
const key = (k: string) => ({ key: k, code: k, shift: false, alt: false, mod: false });
const v = (id: number, x: number, y: number, h: Partial<VertexInfo> = {}): VertexInfo =>
  ({ id, x, y, inX: 0, inY: 0, outX: 0, outY: 0, cubic: false, ...h });

const V4 = v(4, 0, 0);
const V5 = v(5, 10, 0, { inX: -5, outX: 5, cubic: true });
const V6 = v(6, 20, 10);

/** Shape 2 at world [2,0,0,2,100,100]: screen = 100 + 2·local at zoom 1. Records begin/apply/commit/rollback. */
function setup(vertices: VertexInfo[] = [V4, V5, V6], more: PathInfo['paths'] = []) {
  const calls: unknown[][] = [];
  const info: PathInfo = { world: [2, 0, 0, 2, 100, 100], paths: [{ id: 3, closed: false, vertices }, ...more] };
  const core = {
    revision: 0,
    paths: 0, // path queries
    path: () => (core.paths++, info),
    apply: (cmds: Command[]) => (calls.push(['apply', cmds]), []),
    begin: () => void calls.push(['begin']),
    commit: () => void calls.push(['commit']),
    rollback: () => void calls.push(['rollback']),
  };
  const ui = createStore<UiState>({ ...initialUi, selection: [2], editing: 2 });
  const tool = new VertexTool(core, ui);
  const click = (x: number, y: number) => (tool.down(p(x, y)), tool.up());
  return { calls, core, ui, tool, click };
}

const set = (id: number, values: Record<string, number>) =>
  Object.entries(values).map(([key, value]) => ({ op: 'set', id, key, value }));

describe('VertexTool', () => {
  it('drag_anchor_moves_the_vertex', () => {
    const t = setup();
    t.tool.down(p(100, 100));
    t.tool.move(p(110, 104));
    t.tool.up();
    expect(t.calls).toEqual([['begin'], ['apply', set(4, { x: 5, y: 2 })], ['commit']]);
  });

  it('drag_handle_mirrors_unless_alt', () => {
    const t = setup();
    t.tool.down(p(130, 100));
    t.tool.move(p(130, 110));
    expect(t.calls).toEqual([['begin'], ['apply', set(5, { outX: 5, outY: 5, inX: -5, inY: -5 })]]);
    const alt = setup();
    alt.tool.down(p(130, 100, { alt: true }));
    alt.tool.move(p(130, 110, { alt: true }));
    expect(alt.calls).toEqual([['begin'], ['apply', set(5, { outX: 5, outY: 5 })]]);
  });

  it('delete_removes_the_selected_vertex', () => {
    const t = setup();
    t.click(140, 120);
    expect(t.calls).toEqual([]);
    expect(t.tool.key(key('Backspace'))).toBe(true);
    expect(t.calls).toEqual([['apply', [{ op: 'delete', id: 6 }]]]);
    expect(t.ui.get().editing).toBe(2);
  });

  it('delete_on_a_two_vertex_path_deletes_the_shape', () => {
    const t = setup([V4, V6]);
    t.click(140, 120);
    expect(t.tool.key(key('Delete'))).toBe(true);
    expect(t.calls).toEqual([['apply', [{ op: 'delete', id: 2 }]]]);
    expect(t.ui.get().editing).toBeNull();
    expect(t.ui.get().selection).toEqual([]);
  });

  it('delete_on_a_two_vertex_subpath_deletes_only_that_subpath', () => {
    const t = setup([V4, V6], [{ id: 7, closed: true, vertices: [v(8, 0, 20), v(9, 10, 20), v(10, 10, 30)] }]);
    t.click(140, 120);
    expect(t.tool.key(key('Delete'))).toBe(true);
    expect(t.calls).toEqual([['apply', [{ op: 'delete', id: 3 }]]]);
    expect(t.ui.get().editing).toBe(2);
    expect(t.ui.get().selection).toEqual([2]);
  });

  it('escape_and_empty_click_leave', () => {
    const t = setup();
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.ui.get().editing).toBeNull();
    const fresh = setup();
    fresh.click(0, 0);
    expect(fresh.ui.get().editing).toBeNull();
    expect(fresh.ui.get().selection).toEqual([2]);
  });

  it('escape_mid_drag_rolls_back_and_stays_in_edit_mode', () => {
    const t = setup();
    t.tool.down(p(100, 100));
    t.tool.move(p(110, 104));
    expect(t.tool.key(key('Escape'))).toBe(true);
    expect(t.tool.key(key('Backspace'))).toBe(true); // the anchor pressed is selected: deleting it is one step
    expect(t.calls).toEqual([['begin'], ['apply', set(4, { x: 5, y: 2 })], ['rollback'], ['apply', [{ op: 'delete', id: 4 }]]]);
    expect(t.ui.get().editing).toBe(2);
  });

  it('a_handle_pressed_off_its_dot_does_not_jump', () => {
    const t = setup();
    t.tool.down(p(132, 101));
    t.tool.move(p(132, 111));
    expect(t.calls).toEqual([['begin'], ['apply', set(5, { outX: 5, outY: 5, inX: -5, inY: -5 })]]);
  });

  it('the_selected_anchor_belongs_to_its_shape', () => {
    const t = setup();
    t.click(140, 120);
    t.ui.set({ editing: 7, selection: [7] }); // another Shape (the fake reports the same path)
    expect(t.tool.key(key('Backspace'))).toBe(true);
    expect(t.calls).toEqual([]);
  });

  it('a_failing_delete_reports_in_the_status', () => {
    const t = setup();
    t.click(140, 120);
    t.core.apply = () => {
      throw new EditorError('badCommand', 'nope');
    };
    expect(t.tool.key(key('Backspace'))).toBe(true);
    expect(t.ui.get().status).toBe('nope');
    expect(t.ui.get().editing).toBe(2);
  });

  it('hover_reuses_the_path_until_the_revision_moves', () => {
    const t = setup();
    t.tool.cursor(p(0, 0, {}, false));
    t.tool.cursor(p(5, 5, {}, false));
    expect(t.core.paths).toBe(1);
    t.core.revision++;
    t.tool.cursor(p(5, 5, {}, false));
    expect(t.core.paths).toBe(2);
  });

  it('vertex_converts_straight_to_cubic_and_back', () => {
    const t = setup();
    // Vertex 4 is straight at screen (100, 100); double-clicking converts it to cubic with mirrored handles.
    t.tool.dblclick(p(100, 100));
    expect(t.calls).toHaveLength(1);
    const [, cmds] = t.calls[0] as [string, { op: string; id: number; key: string; value: unknown }[]];
    expect(cmds.find((c) => c.key === 'vertexKind')).toEqual({ op: 'set', id: 4, key: 'vertexKind', value: 'cubic' });
    const outX = cmds.find((c) => c.key === 'outX')!.value as number;
    const inX = cmds.find((c) => c.key === 'inX')!.value as number;
    expect(inX).toBeCloseTo(-outX, 6);

    // Vertex 5 is cubic at screen (120, 100); double-clicking converts it back to straight with zeroed handles.
    t.calls.length = 0;
    t.tool.dblclick(p(120, 100));
    expect(t.calls).toEqual([[
      'apply',
      [
        { op: 'set', id: 5, key: 'vertexKind', value: 'straight' },
        { op: 'set', id: 5, key: 'inX', value: 0 },
        { op: 'set', id: 5, key: 'inY', value: 0 },
        { op: 'set', id: 5, key: 'outX', value: 0 },
        { op: 'set', id: 5, key: 'outY', value: 0 },
      ],
    ]]);
  });
});
