// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

// jsdom's URL rejects file: paths for fs, so paths are joined instead.
const bounce = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/bounce.vbie.json')));
vi.mock('../src/io/files', async (load) => ({
  ...(await load<typeof import('../src/io/files')>()),
  openFile: () => Promise.resolve({ name: 'bounce.vbie.json', bytes: bounce, handle: undefined }),
}));

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl);

describe.skipIf(!built && !process.env.CI)('App', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    core?.free();
    core = undefined;
  });

  it('sets_a_fresh_clip_source_for_the_new_document_and_after_open', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} })); // not in jsdom
    core = await EditorCore.create(readFileSync(wasmUrl));
    const tag = vi.spyOn(core, 'setClipSource');
    render(<App core={core} ui={createStore(initialUi)} />);
    expect(tag).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByText('Open'));
    await waitFor(() => expect(tag).toHaveBeenCalledTimes(2));
    const [[first], [second]] = tag.mock.calls;
    expect(second).not.toBe(first);
    expect(core.copy([2]).source).toBe(second);
  });
});
