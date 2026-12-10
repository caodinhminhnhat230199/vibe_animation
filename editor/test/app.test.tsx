// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { treeIds } from '../src/core/types';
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

/** A clipboard event with a working `clipboardData` (jsdom has no ClipboardEvent data). */
function clip(type: 'copy' | 'paste', text = '', target: EventTarget = document.body) {
  const data = new Map([['text/plain', text]]);
  const e = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperty(e, 'clipboardData', { value: { getData: (k: string) => data.get(k) ?? '', setData: (k: string, v: string) => data.set(k, v) } });
  target.dispatchEvent(e);
  return { prevented: e.defaultPrevented, text: data.get('text/plain') ?? '' };
}

describe.skipIf(!built && !process.env.CI)('App clipboard and SVG import', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    core?.free();
    core = undefined;
  });

  it('copies_pastes_and_imports_svg_text', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(readFileSync(wasmUrl));
    core.open(bounce);
    const ui = createStore({ ...initialUi, selection: [2] });
    render(<App core={core} ui={ui} />);
    const count = () => treeIds(core!.tree()).size;
    const before = count();

    const copied = clip('copy');
    expect(copied.prevented).toBe(true);
    expect(JSON.parse(copied.text)).toMatchObject({ vbie: 'nodes', version: 1 });
    expect(clip('paste', copied.text).prevented).toBe(true);
    expect(count()).toBeGreaterThan(before);
    expect(ui.get().selection).not.toEqual([2]);
    core.undo(); // one step
    expect(count()).toBe(before);

    vi.useFakeTimers();
    clip('paste', '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="5" height="5"/></svg>');
    expect(ui.get().toast).toBe('Imported 1 path');
    vi.advanceTimersByTime(4000);
    expect(ui.get().toast).toBe('');
    clip('paste', '<svg'); // malformed: the error goes to the toast
    expect(ui.get().toast).not.toBe('');

    const r = core.revision;
    expect(clip('paste', 'hello').prevented).toBe(false); // not ours
    const input = document.body.appendChild(document.createElement('input'));
    expect(clip('paste', copied.text, input).prevented).toBe(false); // a field keeps its own paste
    expect(clip('copy', '', input).prevented).toBe(false);
    expect(core.revision).toBe(r);
    input.remove();
  });
});
