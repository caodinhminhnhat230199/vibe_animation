// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from '../src/app/App';
import { EditorCore } from '../src/core/editor-core';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

const runId = 'cc6e610f-f0a0-470f-9d90-89c7f2135f41';
const callId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce773';
const plan = { type: 'plan', runId, text: 'Create a rectangle' };
const call = { type: 'tool_call', runId, callId, name: 'create_shape', args: { parentId: 1, kind: 'rect', rect: [40, 40, 60, 60] } };
const result = { type: 'tool_result', runId, callId };
const done = { type: 'done', runId, steps: 1 };
const encode = (...events: object[]) => new TextEncoder().encode(events.map((event) => JSON.stringify(event) + '\n').join(''));
const button = readFileSync(join(import.meta.dirname, '../../fixtures/button.vbie.json'));
const picked = vi.hoisted(() => ({ openFile: vi.fn() }));
vi.mock('../src/io/files', async (load) => ({ ...(await load<typeof import('../src/io/files')>()), openFile: picked.openFile }));

describe('AI draft in the editor', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    picked.openFile.mockReset();
    core?.free();
    core = undefined;
  });

  async function begin(stream?: ReadableStream<Uint8Array>, document?: Uint8Array) {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(new Response(stream ?? encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    vi.stubGlobal('fetch', fetcher);
    core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
    if (document) core.open(document);
    const ui = createStore(initialUi);
    const app = render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('tab', { name: 'AI Agent' }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    return { core, app, ui, fetcher };
  }

  it('accepts the visible draft as one Undo and Redo step', async () => {
    const { core } = await begin();
    const accept = await screen.findByRole('button', { name: 'Accept' });
    expect(core.tree()?.children.map(({ name }) => name)).toEqual(['Rectangle 1']);
    expect(core.canUndo).toBe(false);
    expect(screen.getByRole('img', { name: 'Draft preview' })).toBeDefined();
    fireEvent.click(accept);
    expect(core.undo()).toBe(true);
    expect(core.tree()?.children).toEqual([]);
    expect(core.canUndo).toBe(false);
    expect(core.redo()).toBe(true);
    expect(core.tree()?.children.map(({ name }) => name)).toEqual(['Rectangle 1']);
  });

  it('rejects the draft and restores the exact document without a history entry', async () => {
    const { core } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    expect(core.tree()?.children).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(core.tree()?.children).toEqual([]);
    expect(core.canUndo).toBe(false);
    expect(core.canRedo).toBe(false);
  });

  it('aborts and rolls back a partial draft on unmount', async () => {
    let cancel = 0;
    const { core, app, fetcher } = await begin(new ReadableStream({
      start(controller) { controller.enqueue(encode(plan, call, result)); },
      cancel() { cancel++; },
    }));
    await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
    app.unmount();
    expect(core.tree()?.children).toEqual([]);
    expect(core.canUndo).toBe(false);
    expect(fetcher.mock.calls[0]?.[1]?.signal?.aborted).toBe(true);
    // A real fetch aborts the pending read. A fake stream stays open until the client cancels its reader.
    await waitFor(() => expect(cancel).toBe(1));
  });

  it('discards an open draft before replacing the document', async () => {
    const { core } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    picked.openFile.mockResolvedValueOnce({ bytes: button, name: 'button.vbie.json' });
    const rollback = vi.spyOn(core, 'rollback');
    const open = vi.spyOn(core, 'open');
    fireEvent.click(screen.getByRole('button', { name: 'Open' }));
    await waitFor(() => expect(core.stateMachines().map(({ name }) => name)).toEqual(['Button']));
    expect(rollback.mock.invocationCallOrder[0]).toBeLessThan(open.mock.invocationCallOrder[0]!);
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
  });

  it('discards the draft before entering Preview and makes the inspector inert', async () => {
    const { core } = await begin(undefined, button);
    await screen.findByRole('button', { name: 'Accept' });
    const rollback = vi.spyOn(core, 'rollback');
    const play = vi.spyOn(core, 'playStart');
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(core.playing).toBe(true);
    expect(rollback.mock.invocationCallOrder[0]).toBeLessThan(play.mock.invocationCallOrder[0]!);
    expect(screen.getByRole('tab', { name: 'AI Agent', hidden: true }).closest('.design')?.hasAttribute('inert')).toBe(true);
  });

  it('cancels a draft on Escape while the prompt still has focus', async () => {
    const { core } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
    act(() => prompt.focus());
    fireEvent.keyDown(prompt, { key: 'Escape' });
    expect(core.tree()?.children).toEqual([]);
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
  });
});
