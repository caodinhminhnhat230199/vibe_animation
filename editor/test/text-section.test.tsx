// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { bytesToBase64 } from '../src/core/default-font';
import { EditorCore } from '../src/core/editor-core';
import { DesignPanel } from '../src/panels/DesignPanel';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { TextTool } from '../src/tools/text';

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl) && existsSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm.js'));
const robotoBytes = new Uint8Array(readFileSync(join(import.meta.dirname, '../src/assets/Roboto-Regular.ttf')));
const robotoB64 = () => bytesToBase64(robotoBytes);

describe.skipIf(!built && !process.env.CI)('TextSection inside DesignPanel', () => {
  let core: EditorCore;

  beforeEach(async () => {
    core = await EditorCore.create(readFileSync(wasmUrl));
  });

  afterEach(() => {
    cleanup();
    core.free();
  });

  const makeTextNode = () => {
    const ui = createStore<UiState>({ ...initialUi, tool: 'text' });
    const tool = new TextTool(core, ui, robotoB64);
    const p = { x: 40, y: 50, shift: false, alt: false, mod: false, down: false };
    tool.down(p);
    tool.up(p);
    return ui.get().selection[0];
  };

  it('puts_text_on_the_path_of_a_shape_and_back', () => {
    const textId = makeTextNode();
    const [ring] = core.apply([{ op: 'addShape', parentId: core.artboard()!.id, kind: 'ellipse', rect: [200, 200, 100, 100] }]);
    core.apply([{ op: 'set', id: ring, key: 'name', value: 'Ring' }]);
    const panel = () => {
      const ui = createStore<UiState>({ ...initialUi, selection: [textId] });
      return <DesignPanel core={core} selection={[textId]} revision={core.revision} edit={makeEdit(ui, () => {}, () => core.animations())} keys={null} onError={vi.fn()} />;
    };
    const view = render(panel());
    const before = core.bounds([textId])!.aabb;
    expect(screen.queryByRole('textbox', { name: 'Path offset' })).toBeNull();
    const select = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'On path' });
    expect([...select().options].map((o) => o.text)).toEqual(['None', 'Ring']);
    fireEvent.change(select(), { target: { value: String(ring) } });
    view.rerender(panel());
    const start = core.bounds([textId])!.aabb;
    expect(start[0]).toBeGreaterThan(150);
    const offset = screen.getByRole('textbox', { name: 'Path offset' });
    fireEvent.change(offset, { target: { value: '0.5' } });
    fireEvent.keyDown(offset, { key: 'Enter' });
    expect(core.text(textId)).toMatchObject({ textPathId: ring, textPathOffset: 0.5 });
    expect(core.bounds([textId])!.aabb).not.toEqual(start);
    view.rerender(panel());
    fireEvent.change(select(), { target: { value: '0' } });
    expect(core.text(textId)!.textPathId).toBeNull();
    expect(core.bounds([textId])!.aabb).toEqual(before);
  });

  it('edits_layout_runs_imports_font_and_keys_in_animate_mode', async () => {
    const textId = makeTextNode();
    const ui = createStore<UiState>({ ...initialUi, selection: [textId] });
    const edit = makeEdit(ui, () => {}, () => core.animations());
    const onError = vi.fn();
    const view = render(
      <DesignPanel core={core} selection={[textId]} revision={core.revision} edit={edit} keys={null} onError={onError} />,
    );
    const rerender = (keys: { animation: ReturnType<EditorCore['animations']>[number]; time: number } | null = null) =>
      view.rerender(<DesignPanel core={core} selection={[textId]} revision={core.revision} edit={edit} keys={keys} onError={onError} />);

    // Renders TextSection without crashing on Text's blendMode
    expect(screen.getByRole('button', { name: 'Add run' })).toBeTruthy();
    fireEvent.change(screen.getByRole('combobox', { name: 'Align' }), { target: { value: 'center' } });
    fireEvent.change(screen.getByRole('combobox', { name: 'Wrap' }), { target: { value: 'noWrap' } });
    fireEvent.change(screen.getByRole('combobox', { name: 'Overflow' }), { target: { value: 'clip' } });

    const lineHeight = screen.getByRole('textbox', { name: 'Line height' });
    fireEvent.change(lineHeight, { target: { value: '1.5' } });
    fireEvent.keyDown(lineHeight, { key: 'Enter' });

    const letterSpacing = screen.getByRole('textbox', { name: 'Letter spacing' });
    fireEvent.change(letterSpacing, { target: { value: '2' } });
    fireEvent.keyDown(letterSpacing, { key: 'Enter' });

    const runName = screen.getByRole('textbox', { name: 'Run name' });
    fireEvent.focus(runName);
    fireEvent.change(runName, { target: { value: 'title' } });
    fireEvent.keyDown(runName, { key: 'Enter' });
    fireEvent.blur(runName); // synchronous blur after Enter does not double-commit

    const runText = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Run text' });
    fireEvent.focus(runText);
    fireEvent.change(runText, { target: { value: 'Reverted' } });
    fireEvent.keyDown(runText, { key: 'Escape' });
    fireEvent.blur(runText);
    expect(core.text(textId)!.runs[0].text).toBe('Text');

    fireEvent.focus(runText);
    fireEvent.change(runText, { target: { value: 'Hello Vbie' } });
    fireEvent.blur(runText);

    const fontSize = screen.getByRole('textbox', { name: 'Size' });
    fireEvent.change(fontSize, { target: { value: '36' } });
    fireEvent.keyDown(fontSize, { key: 'Enter' });

    const hex = screen.getByRole('textbox', { name: 'Hex' });
    fireEvent.change(hex, { target: { value: '3B5BDB' } });
    fireEvent.keyDown(hex, { key: 'Enter' });

    rerender();
    const t = core.text(textId)!;
    expect(t.align).toBe('center');
    expect(t.wrap).toBe('noWrap');
    expect(t.overflow).toBe('clip');
    expect(t.lineHeight).toBeCloseTo(1.5, 4);
    expect(t.letterSpacing).toBeCloseTo(2, 4);
    expect(t.runs[0].name).toBe('title');
    expect(t.runs[0].text).toBe('Hello Vbie');
    expect(t.runs[0].fontSize).toBeCloseTo(36, 4);
    expect(t.runs[0].color).toBe('#FF3B5BDB');

    // Add + remove run
    const removeBefore = screen.getByRole<HTMLButtonElement>('button', { name: 'Remove run' });
    expect(removeBefore.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Add run' }));
    rerender();
    expect(core.text(textId)!.runs).toHaveLength(2);
    const removeButtons = screen.getAllByRole<HTMLButtonElement>('button', { name: 'Remove run' });
    expect(removeButtons[0].disabled).toBe(false);
    fireEvent.click(removeButtons[1]);
    rerender();
    expect(core.text(textId)!.runs).toHaveLength(1);

    // Reject oversized font (> 16 MB) before reading
    const fileInput = screen.getByLabelText('Import font') as HTMLInputElement;
    const huge = new File([new Uint8Array(4)], 'Huge.ttf', { type: 'font/ttf' });
    Object.defineProperty(huge, 'size', { value: 16 * 1024 * 1024 + 1 });
    fireEvent.change(fileInput, { target: { files: [huge] } });
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('16 MB'));

    // Reject invalid font under real makeEdit -> shows alert AND updates status cleanly
    const badFile = new File([new Uint8Array([1, 2, 3])], 'Bad.ttf', { type: 'font/ttf' });
    Object.defineProperty(badFile, 'arrayBuffer', { value: async () => new Uint8Array([1, 2, 3]).buffer });
    fireEvent.change(fileInput, { target: { files: [badFile] } });
    await waitFor(() => expect(onError).toHaveBeenCalledTimes(2));
    expect(screen.getByRole('alert')).toBeTruthy();

    // Valid import clears previous fontError and assigns the new FontAsset
    const goodFile = new File([robotoBytes], 'CustomSans.ttf', { type: 'font/ttf' });
    Object.defineProperty(goodFile, 'arrayBuffer', { value: async () => robotoBytes.buffer.slice(0) });
    fireEvent.change(fileInput, { target: { files: [goodFile] } });
    await waitFor(() => expect(core.fonts()).toHaveLength(2));
    rerender();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(core.fonts()[1].name).toBe('CustomSans');
    expect(core.text(textId)!.runs[0].fontId).toBe(core.fonts()[1].id);

    // Unmounting while Run text has an open live preview cancels cleanly (no leaked transaction)
    const liveArea = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Run text' });
    fireEvent.focus(liveArea);
    fireEvent.change(liveArea, { target: { value: 'Mid-edit' } });
    view.unmount();
    expect(core.text(textId)!.runs[0].text).toBe('Hello Vbie');
    expect(core.apply([{ op: 'set', id: textId, key: 'align', value: 'right' }])).toEqual([]);

    // Re-mount and test Animate mode diamond key toggles
    ui.set({ mode: 'animate' });
    const [animId] = core.apply([{ op: 'addAnimation', duration: 2 }]);
    core.setPose({ animation: animId, time: 0.5 });
    const anim = () => core.animations()[0];
    const animView = render(
      <DesignPanel core={core} selection={[textId]} revision={core.revision} edit={edit} keys={{ animation: anim(), time: 0.5 }} onError={onError} />,
    );
    for (const keyLabel of ['Line height', 'Letter spacing', 'Font size', 'Color']) {
      fireEvent.click(screen.getByRole('button', { name: `Keyframe ${keyLabel}` }));
      animView.rerender(
        <DesignPanel core={core} selection={[textId]} revision={core.revision} edit={edit} keys={{ animation: anim(), time: 0.5 }} onError={onError} />,
      );
    }
    const keys = anim().properties.map((p) => p.key);
    expect(keys).toEqual(expect.arrayContaining(['lineHeight', 'letterSpacing', 'fontSize', 'color']));
  });
});
