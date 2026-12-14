import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { makeEdit, structuralActions } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { LiveEdit } from '../src/core/live';
import type { TreeNode } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { PenTool } from '../src/tools/pen';

const groups = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/groups.vbie.json')));
const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl);

const find = (n: TreeNode | null, id: number): TreeNode | undefined =>
  !n ? undefined : n.id === id ? n : n.children.map((c) => find(c, id)).find(Boolean);
const p = (x: number, y: number) => ({ x, y, shift: false, alt: false, mod: false, down: true });

describe.skipIf(!built && !process.env.CI)('app edits', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    core?.free();
    core = undefined;
  });

  async function setup(selection: number[] = [], tool: UiState['tool'] = 'select') {
    core = await EditorCore.create(readFileSync(wasmUrl));
    core.open(groups);
    const ui = createStore<UiState>({ ...initialUi, tool, selection, camera: { x: 0, y: 0, zoom: 1 } });
    const pen = new PenTool(core, ui);
    const edit = makeEdit(ui, () => (ui.get().tool === 'pen' ? pen.finish() : undefined));
    return { core, ui, pen, edit, actions: structuralActions(core, ui, edit) };
  }

  it('a_rename_during_a_pen_session_is_its_own_undo_step', async () => {
    const { core, ui, pen, edit } = await setup([], 'pen');
    const click = (x: number, y: number) => (pen.down(p(x, y)), pen.up());
    click(10, 10);
    click(110, 10); // session open
    edit(() => core.apply([{ op: 'set', id: 2, key: 'name', value: 'Box' }]));
    const path = ui.get().selection[0]; // the finished path
    ui.set({ tool: 'pen' });
    click(10, 200);
    click(110, 200); // the next pen change rolls back only its own session
    pen.finish();
    expect(find(core.tree(), 2)?.name).toBe('Box');
    core.undo(); // the second path
    expect(find(core.tree(), 2)?.name).toBe('Box');
    core.undo(); // the rename alone
    expect(find(core.tree(), 2)?.name).toBe('Outer');
    expect(find(core.tree(), path)).toBeDefined();
  });

  it('a_paste_during_a_color_drag_commits_the_drag_first', async () => {
    const { core, edit } = await setup();
    const live = new LiveEdit(core);
    const color = () => core.props([12]).color?.value;
    const drag = (c: string) => edit(() => live.change(() => [{ op: 'set', id: 12, key: 'color', value: c }], 'preview'), live);
    drag('#FF00FF00');
    drag('#FF0000FF'); // the same open step
    const clip = core.copy([9]);
    let pasted: number[] = [];
    edit(() => (pasted = core.apply([{ op: 'paste', parentId: 1, objects: clip.objects, source: clip.source }])));
    expect(live.open).toBe(false);
    expect(color()).toBe('#FF0000FF');
    core.undo(); // the paste alone
    expect(find(core.tree(), pasted[0])).toBeUndefined();
    expect(color()).toBe('#FF0000FF');
    core.undo(); // the drag, one step
    expect(color()).toBe('#FFE03131');
  });

  it('a_rejected_command_goes_to_the_status_line', async () => {
    const { core, ui, edit } = await setup();
    edit(() => core.apply([{ op: 'delete', id: 999 }]));
    expect(ui.get().status).not.toBe('');
    expect(() => edit(() => { throw new Error('boom'); })).toThrow('boom');
  });

  it('structural_actions_set_the_selection', async () => {
    const { core, ui, actions } = await setup([9, 13]);
    actions.group();
    const [group] = ui.get().selection;
    expect(find(core.tree(), group)?.children.map((c) => c.id)).toEqual([9, 13]);
    ui.set({ selection: [group, 4] });
    actions.ungroup();
    expect(ui.get().selection).toEqual([9, 13, 4]); // the group's children, then the non-Group id
    ui.set({ selection: [9] });
    actions.duplicate();
    const [copy] = ui.get().selection;
    expect(copy).not.toBe(9);
    expect(find(core.tree(), copy)?.name).toBe('Red');
    ui.set({ selection: [8, 9] }); // 9 is under 8
    actions.delete();
    expect(ui.get().selection).toEqual([]);
    expect(find(core.tree(), 8)).toBeUndefined();
    core.undo(); // one step
    expect(find(core.tree(), 9)).toBeDefined();
  });

  it('structural_actions_skip_an_empty_selection', async () => {
    const { core, ui, actions } = await setup();
    const revision = core.revision;
    for (const a of Object.values(actions)) a();
    expect(core.revision).toBe(revision);
    expect(ui.get().selection).toEqual([]);
    expect(core.canUndo).toBe(false);
  });

  it('edit_pauses_playback', async () => {
    const { ui, edit } = await setup();
    ui.set({ playing: true });
    let ran = false;
    edit(() => {
      expect(ui.get().playing).toBe(false); // before run: nothing keys a moving playhead
      ran = true;
    });
    expect([ran, ui.get().playing]).toEqual([true, false]);
  });

  it('edit_is_refused_in_preview', () => {
    const ui = createStore<UiState>({ ...initialUi, preview: true });
    const finish = vi.fn();
    const edit = makeEdit(ui, finish);
    const run = vi.fn();
    edit(run);
    expect(run).not.toHaveBeenCalled();
    expect(finish).not.toHaveBeenCalled();
    expect(ui.get().status).toBe('Leave Preview to edit');
  });
});
