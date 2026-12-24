// @vitest-environment jsdom
import { cleanup, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { FileTooLarge } from '../src/io/files';
import { PSD_TOO_BIG, psdImportMessage } from '../src/io/psd';
import { createStore, type Store } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { chooseMenu } from './menu';

const picked = vi.hoisted(() => ({ openFile: vi.fn() }));
vi.mock('../src/io/files', async (load) => ({
  ...(await load<typeof import('../src/io/files')>()),
  openFile: picked.openFile,
}));

const wasmBytes = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const psd = new Uint8Array(readFileSync(join(import.meta.dirname, '../../core/crates/vbie-editor-core/tests/psd/character.psd')));

let core: EditorCore;
let ui: Store<UiState>;

beforeEach(async () => {
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
  core = await EditorCore.create(wasmBytes);
  ui = createStore(initialUi);
  render(<App core={core} ui={ui} />);
});

afterEach(() => {
  cleanup();
  picked.openFile.mockReset();
  vi.unstubAllGlobals();
  core.free();
});

describe('PSD import', () => {
  it('formats_import_report_messages', () => {
    const layer = { name: 'face', imageId: 4, boneId: 3 };
    const report = { width: 1, height: 1, layers: [layer], skipped: {}, simplified: {} };
    expect(psdImportMessage(report)).toBe('Imported 1 layer');
    expect(psdImportMessage({ ...report, layers: [layer, layer], skipped: { hidden: 2 }, simplified: { blendMode: 1, clipping: 3 } }))
      .toBe('Imported 2 layers · skipped: 2 hidden · not applied: 1 blend mode, 3 clipping mask');
  });

  it('imports_from_the_menu_selects_the_group_and_undoes_in_one_step', async () => {
    picked.openFile.mockResolvedValueOnce({ name: 'Mèo.PSD', bytes: psd });
    chooseMenu('Insert', 'Import PSD layers…');
    await waitFor(() => expect(screen.getByText('Imported 5 layers')).toBeTruthy());
    expect(picked.openFile).toHaveBeenCalledWith(undefined, 'psd', 64 * 1024 * 1024);
    const group = core.tree()!.children[0]!;
    expect(group.name).toBe('Mèo');
    expect(ui.get().selection).toEqual([group.id]);
    expect(group.children.map((bone) => bone.children[0]!.name)).toEqual(['back hair', 'topwear', 'face', 'eyes', 'front hair']);
    expect(core.undo()).toBe(true);
    expect(core.tree()!.children).toEqual([]);
  });

  it('reports_bad_and_oversize_files_without_changing_the_document', async () => {
    const revision = core.docRevision;
    picked.openFile.mockResolvedValueOnce({ name: 'bad.psd', bytes: new Uint8Array([1, 2, 3, 4]) });
    chooseMenu('Insert', 'Import PSD layers…');
    await waitFor(() => expect(screen.getByText('cannot import the PSD: choose a PSD file')).toBeTruthy());
    picked.openFile.mockRejectedValueOnce(new FileTooLarge('huge.psd'));
    chooseMenu('Insert', 'Import PSD layers…');
    await waitFor(() => expect(screen.getByText(PSD_TOO_BIG)).toBeTruthy());
    expect(core.docRevision).toBe(revision);
  });
});
