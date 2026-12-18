// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { FIGMA_TOO_BIG, figmaImportMessage } from '../src/io/figma';
import { FileTooLarge } from '../src/io/files';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

const picked = vi.hoisted(() => ({ openFile: vi.fn() }));
vi.mock('../src/io/files', async (load) => ({
  ...(await load<typeof import('../src/io/files')>()),
  openFile: picked.openFile,
}));

const wasmBytes = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));

let core: EditorCore | undefined;

afterEach(() => {
  cleanup();
  picked.openFile.mockReset();
  vi.unstubAllGlobals();
  core?.free();
  core = undefined;
});

describe('Figma JSON import', () => {
  it('formats_import_report_messages', () => {
    expect(figmaImportMessage({ width: 100, height: 40, nodes: 1, effects: 0, layouts: 0, skipped: {} }))
      .toBe('Imported 1 node');
    expect(figmaImportMessage({ width: 100, height: 40, nodes: 3, effects: 2, layouts: 1, skipped: { paint: 1 } }))
      .toBe('Imported 3 nodes · 1 layout · 2 effects · skipped: 1 paint');
  });

  it('imports_figma_json_via_core_and_undoes_in_one_step', async () => {
    core = await EditorCore.create(wasmBytes);
    const figma = JSON.stringify({
      type: 'FRAME',
      name: 'Button',
      x: 10,
      y: 20,
      width: 120,
      height: 44,
      layoutMode: 'HORIZONTAL',
      children: [
        {
          type: 'RECTANGLE',
          name: 'Dot',
          x: 16,
          y: 34,
          width: 16,
          height: 16,
          fills: [{ type: 'SOLID', color: { r: 0, g: 0.8, b: 1, a: 1 } }],
        },
      ],
    });
    const { id, report } = core.importFigma(figma, 'ImportedButton', [0, 0]);
    expect(id).toBeGreaterThan(1);
    expect(report.nodes).toBe(2);
    expect(report.layouts).toBe(1);
    expect(core.tree()?.children.map((c) => c.name)).toEqual(['ImportedButton']);

    expect(core.undo()).toBe(true);
    expect(core.tree()?.children).toEqual([]);
  });

  it('imports_from_toolbar_and_handles_oversize_error', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(wasmBytes);
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    const payload = JSON.stringify({
      type: 'RECTANGLE',
      name: 'Card',
      x: 0,
      y: 0,
      width: 80,
      height: 40,
      fills: [{ type: 'SOLID', color: { r: 1, g: 0.5, b: 0.2, a: 1 } }],
    });
    picked.openFile.mockResolvedValueOnce({ name: 'card.json', bytes: new TextEncoder().encode(payload) });
    fireEvent.click(screen.getByRole('button', { name: 'Import Figma' }));
    await waitFor(() => expect(screen.getByText(/Imported 1 node/)).toBeTruthy());
    expect(core.tree()?.children.map((c) => c.name)).toEqual(['card']);

    picked.openFile.mockRejectedValueOnce(new FileTooLarge('huge.json'));
    fireEvent.click(screen.getByRole('button', { name: 'Import Figma' }));
    await waitFor(() => expect(screen.getByText(FIGMA_TOO_BIG)).toBeTruthy());
  });
});
