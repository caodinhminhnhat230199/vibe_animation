import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { BoneTool } from '../src/tools/bone';
import type { KeyIn, PointerIn } from '../src/tools/tool';
import { drawBones } from '../src/viewport/overlay';

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl) && existsSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm.js'));

const pt = (x: number, y: number, opts: Partial<PointerIn> = {}): PointerIn => ({
  x, y, shift: false, alt: false, mod: false, down: false, ...opts,
});
const key = (k: string): KeyIn => ({ key: k, code: k, shift: false, alt: false, mod: false });

describe.skipIf(!built && !process.env.CI)('BoneTool & bone overlay', () => {
  let core: EditorCore;

  beforeEach(async () => {
    core = await EditorCore.create(readFileSync(wasmUrl));
  });

  afterEach(() => {
    core.free();
  });

  it('click_drops_50_unit_bone_and_chains_children', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'bone' });
    const tool = new BoneTool(core, ui);
    expect(tool.cursor()).toBe('crosshair');

    // First click creates Root bone under Artboard, keeping tool active and selecting b1.
    tool.down(pt(50, 80, { mod: true }));
    tool.up(pt(50, 80, { mod: true }));
    expect(ui.get().tool).toBe('bone');
    const [b1] = ui.get().selection;
    expect(core.rig().bones).toHaveLength(1);
    expect(core.rig().bones[0].boneLength).toBe(50);
    expect(core.rig().bones[0].parentId).toBe(core.artboard()!.id);

    // Dragging while b1 is selected chains b2 under b1 with dragged length & rotation!
    tool.down(pt(100, 80, { mod: true }));
    tool.move(pt(100, 140, { mod: true }));
    tool.up(pt(100, 140, { mod: true }));
    const [b2] = ui.get().selection;
    expect(b2).not.toBe(b1);
    const bones = core.rig().bones;
    expect(bones).toHaveLength(2);
    expect(bones[1].parentId).toBe(b1);
    expect(bones[1].start[0]).toBeCloseTo(100, 3);
    expect(bones[1].start[1]).toBeCloseTo(80, 3);
    expect(bones[1].tip[0]).toBeCloseTo(100, 3);
    expect(bones[1].tip[1]).toBeCloseTo(140, 3);
    expect(bones[1].boneLength).toBeCloseTo(60, 3);
    expect(bones[1].rotation).toBeCloseTo(Math.PI / 2, 3);
  });

  it('drag_with_shift_snaps_45deg_and_draws_overlay', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'bone' });
    const tool = new BoneTool(core, ui);
    const ctx = {
      save: vi.fn(), restore: vi.fn(), beginPath: vi.fn(), moveTo: vi.fn(), lineTo: vi.fn(),
      closePath: vi.fn(), fill: vi.fn(), stroke: vi.fn(), arc: vi.fn(), setLineDash: vi.fn(),
      lineWidth: 1, strokeStyle: '', fillStyle: '',
    } as unknown as CanvasRenderingContext2D;

    tool.down(pt(100, 100, { mod: true }));
    tool.move(pt(140, 142, { mod: true, shift: true }));
    tool.overlay(ctx, ui.get().camera);
    expect(ctx.arc).toHaveBeenCalledTimes(2);
    tool.up(pt(140, 142, { mod: true, shift: true }));

    const b = core.rig().bones[0];
    expect(b.rotation).toBeCloseTo(Math.PI / 4, 3);

    drawBones(ctx, core.rig().bones, [b.id], ui.get().camera);
    expect(ctx.closePath).toHaveBeenCalledTimes(2); // once for tool overlay, once for drawBones
  });

  it('escape_cancels_drag_or_returns_to_select_and_handles_missing_artboard', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'bone' });
    const tool = new BoneTool(core, ui);

    tool.down(pt(20, 20, { mod: true }));
    tool.move(pt(80, 20, { mod: true }));
    expect(tool.key(key('Escape'))).toBe(true);
    expect(ui.get().tool).toBe('bone');
    expect(core.rig().bones).toHaveLength(0);

    expect(tool.key(key('Escape'))).toBe(true);
    expect(ui.get().tool).toBe('select');
    expect(tool.key(key('Enter'))).toBe(false);

    vi.spyOn(core, 'artboard').mockReturnValueOnce(null);
    tool.down(pt(10, 10));
    tool.up(pt(60, 10));
    expect(core.rig().bones).toHaveLength(0);
  });

  it('chains_under_mirrored_nonuniform_parent_using_its_full_world_matrix', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'bone' });
    const tool = new BoneTool(core, ui);
    const [parent] = core.apply([{ op: 'addBone', parentId: core.artboard()!.id, x: 100, y: 100, boneLength: 50 }]);
    core.apply([{ op: 'set', id: parent, key: 'scaleX', value: 2 }, { op: 'set', id: parent, key: 'scaleY', value: -1 }]);
    ui.set({ selection: [parent] });
    tool.down(pt(140, 90, { mod: true }));
    tool.move(pt(140, 70, { mod: true }));
    tool.up(pt(140, 70, { mod: true }));
    const child = core.rig().bones[1];
    expect(child.parentId).toBe(parent);
    expect(child.start[0]).toBeCloseTo(140, 3);
    expect(child.start[1]).toBeCloseTo(90, 3);
    expect(child.tip[0]).toBeCloseTo(140, 3);
    expect(child.tip[1]).toBeCloseTo(70, 3);
  });

  it('uses_the_dragged_length_at_high_zoom', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'bone', camera: { ...initialUi.camera, zoom: 10 } });
    const tool = new BoneTool(core, ui);
    tool.down(pt(100, 100, { mod: true }));
    tool.move(pt(105, 100, { mod: true }));
    tool.up(pt(105, 100, { mod: true }));
    expect(core.rig().bones[0].boneLength).toBeCloseTo(0.5, 3);
  });
});
