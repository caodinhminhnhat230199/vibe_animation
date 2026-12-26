// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { CommandPalette } from '../src/app/CommandPalette';
import { buildEditorActions, filterActions, fuzzyMatch, type CommandContext } from '../src/app/commands';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { defaultViewOptions, initialUi } from '../src/store/ui';

const wasmBytes = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));

let core: EditorCore | undefined;

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  core?.free();
  core = undefined;
});

function stubBrowser() {
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
}

function makeCtx(overrides: Partial<CommandContext> = {}): CommandContext {
  return {
    preview: false,
    canUndo: true,
    canRedo: false,
    selection: [2, 3],
    hasMachines: true,
    viewOptions: { ...defaultViewOptions },
    onTool: vi.fn(),
    onMode: vi.fn(),
    onPreview: vi.fn(),
    onUndo: vi.fn(),
    onRedo: vi.fn(),
    onOpen: vi.fn(),
    onSave: vi.fn(),
    onExport: vi.fn(),
    onImportSvg: vi.fn(),
    onGroup: vi.fn(),
    onUngroup: vi.fn(),
    onDuplicate: vi.fn(),
    onDelete: vi.fn(),
    onAction: vi.fn(),
    onAlign: vi.fn(),
    onToggleMask: vi.fn(),
    onBooleanOp: vi.fn(),
    onAddEffect: vi.fn(),
    onToggleView: vi.fn(),
    onZoom: vi.fn(),
    onOpenAgent: vi.fn(),
    onOpenSettings: vi.fn(),
    ...overrides,
  };
}

describe('CommandPalette', () => {
  it('fuzzy_match_ranks_exact_and_subsequence_matches', () => {
    const actions = buildEditorActions(makeCtx());
    const prefix = filterActions(actions, 'Undo');
    expect(prefix[0]?.id).toBe('history.undo');

    const subseq = fuzzyMatch('buni', actions.find((a) => a.id === 'bool.union')!);
    expect(subseq.matched).toBe(true);
    expect(subseq.score).toBeGreaterThan(0);

    expect(filterActions(actions, 'zzzznotacommand')).toEqual([]);
  });

  it('palette_opens_on_mod_k_filters_and_executes_action', async () => {
    stubBrowser();
    core = await EditorCore.create(wasmBytes);
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();
    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', metaKey: true });

    const dialog = screen.getByRole('dialog', { name: 'Command Palette' });
    expect(dialog).toBeTruthy();
    const input = screen.getByLabelText('Search commands');
    fireEvent.change(input, { target: { value: 'Tool: Rectangle' } });
    fireEvent.keyDown(input, { key: 'Enter' });

    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();
    expect(ui.get().tool).toBe('rect');

    // Re-open with Ctrl+K and execute via click
    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', ctrlKey: true });
    const rulers = screen.getByRole('option', { name: /Show Rulers/i });
    fireEvent.click(rulers);
    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();
    expect(ui.get().viewOptions?.rulers).toBe(true);
  });

  it('focuses a scoped AI prompt for the selected node', async () => {
    stubBrowser();
    core = await EditorCore.create(wasmBytes);
    const [shape] = core.apply([{ op: 'addShape', parentId: 1, kind: 'rect', rect: [0, 0, 20, 20] }]);
    const ui = createStore({ ...initialUi, selection: [shape] });
    render(<App core={core} ui={ui} />);

    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', metaKey: true });
    const search = screen.getByLabelText('Search commands');
    fireEvent.change(search, { target: { value: 'Ask AI to edit selection' } });
    expect(screen.getByRole('option', { name: /Ask AI to edit selection/ }).getAttribute('aria-disabled')).toBe('false');
    fireEvent.keyDown(search, { key: 'Enter' });
    expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Describe an edit' }));
    expect((screen.getByRole('checkbox', { name: /Scope to selection/ }) as HTMLInputElement).checked).toBe(true);
  });

  it('palette_disabled_actions_not_run_in_preview', () => {
    const ctx = makeCtx({ preview: true });
    const actions = buildEditorActions(ctx);
    const onClose = vi.fn();
    render(<CommandPalette open={true} actions={actions} onClose={onClose} />);

    const input = screen.getByLabelText('Search commands');
    fireEvent.change(input, { target: { value: 'Undo' } });
    const undoOption = screen.getByRole('option', { name: /Undo/i });
    expect(undoOption.getAttribute('aria-disabled')).toBe('true');

    fireEvent.click(undoOption);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(ctx.onUndo).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    // View actions remain enabled in preview
    fireEvent.change(input, { target: { value: 'Show Rulers' } });
    const rulersOption = screen.getByRole('option', { name: /Show Rulers/i });
    expect(rulersOption.getAttribute('aria-disabled')).toBe('false');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(ctx.onToggleView).toHaveBeenCalledWith('rulers');
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('closes_when_focus_moves_outside_the_palette', () => {
    const onClose = vi.fn();
    render(<><button>Outside</button><CommandPalette open actions={[]} onClose={onClose} /></>);
    const input = screen.getByLabelText('Search commands');
    fireEvent.blur(input, { relatedTarget: screen.getByRole('button', { name: 'Outside' }) });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('ignores_editable_targets_and_closes_on_escape_or_mod_k', async () => {
    stubBrowser();
    core = await EditorCore.create(wasmBytes);
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    const textbox = document.createElement('input');
    document.body.appendChild(textbox);
    fireEvent.keyDown(textbox, { key: 'k', code: 'KeyK', metaKey: true });
    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();
    textbox.remove();

    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', metaKey: true });
    const input = screen.getByLabelText('Search commands');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();

    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', metaKey: true });
    fireEvent.keyDown(screen.getByLabelText('Search commands'), { key: 'k', code: 'KeyK', metaKey: true });
    expect(screen.queryByRole('dialog', { name: 'Command Palette' })).toBeNull();
  });
});
