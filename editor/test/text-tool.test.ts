import { existsSync, readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { bytesToBase64 } from '../src/core/default-font';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { TextTool } from '../src/tools/text';
import type { KeyIn, PointerIn } from '../src/tools/tool';

const wasmUrl = new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_editor_wasm.js', import.meta.url));
const robotoBytes = new Uint8Array(readFileSync(new URL('../src/assets/Roboto-Regular.ttf', import.meta.url)));
const robotoB64 = () => bytesToBase64(robotoBytes);

const pt = (x: number, y: number, opts: Partial<PointerIn> = {}): PointerIn => ({
  x, y, shift: false, alt: false, mod: false, down: false, ...opts,
});
const key = (k: string): KeyIn => ({ key: k, code: k, shift: false, alt: false, mod: false });

describe.skipIf(!built && !process.env.CI)('TextTool', () => {
  let core: EditorCore;

  beforeEach(async () => {
    core = await EditorCore.create(readFileSync(wasmUrl));
  });

  afterEach(() => {
    core.free();
  });

  it('click_drops_auto_sized_text_and_reuses_single_font_asset', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'text' });
    const tool = new TextTool(core, ui, robotoB64);
    expect(tool.cursor()).toBe('text');

    tool.down(pt(40, 60));
    tool.up(pt(40, 60));

    expect(core.fonts()).toHaveLength(1);
    expect(core.fonts()[0].name).toBe('Roboto');
    expect(ui.get().tool).toBe('select');
    const [tid1] = ui.get().selection;
    const t1 = core.text(tid1);
    expect(t1?.width).toBe(0);
    expect(t1?.height).toBe(0);
    expect(t1?.runs[0].fontId).toBe(core.fonts()[0].id);

    ui.set({ tool: 'text' });
    tool.down(pt(80, 120));
    tool.up(pt(80, 120));
    expect(core.fonts()).toHaveLength(1); // reused existing FontAsset
    expect(ui.get().selection).toHaveLength(1);
    expect(ui.get().selection[0]).not.toBe(tid1);

    expect(core.undo()).toBe(true);
    expect(core.tree()?.children.map((c) => c.id)).toEqual([tid1]);
  });

  it('drag_creates_fixed_box_and_renders_overlay', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'text' });
    const tool = new TextTool(core, ui, robotoB64);
    const ctx = {
      save: vi.fn(), restore: vi.fn(), beginPath: vi.fn(), moveTo: vi.fn(), lineTo: vi.fn(),
      stroke: vi.fn(), setLineDash: vi.fn(), strokeRect: vi.fn(), lineWidth: 1, strokeStyle: '',
    } as unknown as CanvasRenderingContext2D;

    tool.down(pt(20, 30, { mod: true }));
    tool.move(pt(160, 90, { mod: true }));
    tool.overlay(ctx, ui.get().camera);
    expect((ctx.setLineDash as ReturnType<typeof vi.fn>)).toHaveBeenCalledWith([4, 3]);
    expect((ctx.strokeRect as ReturnType<typeof vi.fn>)).toHaveBeenCalled();

    tool.up(pt(160, 90, { mod: true }));
    const t = core.text(ui.get().selection[0]);
    expect(t?.width).toBe(140);
    expect(t?.height).toBe(60);
  });

  it('escape_cancels_drag_or_leaves_tool_and_errors_roll_back', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'text' });
    const failing = new TextTool(core, ui, () => { throw new Error('missing font'); });
    failing.down(pt(10, 10));
    failing.up(pt(10, 10));
    expect(ui.get().status).toContain('missing font');
    expect(core.tree()?.children).toEqual([]);
    // Rolled back cleanly so further edits succeed
    expect(core.apply([{ op: 'addShape', parentId: core.artboard()!.id, kind: 'rect', rect: [0, 0, 20, 20] }])).toHaveLength(1);

    const tool = new TextTool(core, ui, robotoB64);
    tool.down(pt(10, 10));
    tool.move(pt(50, 50));
    expect(tool.key(key('Escape'))).toBe(true);
    expect(ui.get().tool).toBe('text');
    expect(tool.key(key('Escape'))).toBe(true);
    expect(ui.get().tool).toBe('select');
    expect(tool.key(key('Enter'))).toBe(false);
  });

  it('supports_shift_alt_drag_zero_area_drag_cancel_and_missing_artboard', () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'text' });
    const tool = new TextTool(core, ui, robotoB64);
    const strokeRect = vi.fn();
    const ctx = {
      save: vi.fn(), restore: vi.fn(), beginPath: vi.fn(), moveTo: vi.fn(), lineTo: vi.fn(),
      stroke: vi.fn(), setLineDash: vi.fn(), strokeRect, lineWidth: 1, strokeStyle: '',
    } as unknown as CanvasRenderingContext2D;

    // Shift + Alt drag: square + centered around from(100, 100) to (130, 110) -> half-size 30 -> 60x60 at (70, 70)
    tool.down(pt(100, 100, { mod: true, shift: true, alt: true }));
    tool.move(pt(130, 110, { mod: true, shift: true, alt: true }));
    tool.overlay(ctx, ui.get().camera);
    expect(strokeRect).toHaveBeenLastCalledWith(70.5, 70.5, 60, 60);
    tool.up(pt(130, 110, { mod: true, shift: true, alt: true }));
    const t = core.text(ui.get().selection[0])!;
    expect(t.width).toBe(60);
    expect(t.height).toBe(60);

    // Drag back to start (zero area) -> auto-sized [50, 50, 0, 0]
    ui.set({ tool: 'text' });
    tool.down(pt(50, 50, { mod: true }));
    tool.move(pt(80, 80, { mod: true }));
    tool.up(pt(50, 50, { mod: true }));
    const autoT = core.text(ui.get().selection[0])!;
    expect(autoT.width).toBe(0);
    expect(autoT.height).toBe(0);

    // Cancel clears gesture without creating
    const countBefore = core.tree()!.children.length;
    tool.down(pt(10, 10));
    tool.move(pt(40, 40));
    tool.cancel();
    tool.up(pt(40, 40));
    expect(core.tree()!.children.length).toBe(countBefore);

    // Missing artboard is a silent no-op
    vi.spyOn(core, 'artboard').mockReturnValueOnce(null);
    tool.down(pt(10, 10));
    tool.up(pt(30, 30));
    expect(core.tree()!.children.length).toBe(countBefore);
  });
});
