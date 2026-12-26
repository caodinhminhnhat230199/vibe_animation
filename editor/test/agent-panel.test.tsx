// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { deflateSync } from 'node:zlib';
import { afterEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { App } from '../src/app/App';
import * as references from '../src/core/agent-reference';
import { EditorCore } from '../src/core/editor-core';
import { saveMotions } from '../src/core/my-motions';
import { saveStyle } from '../src/core/my-style';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { chooseMenu } from './menu';

const runId = 'cc6e610f-f0a0-470f-9d90-89c7f2135f41';
const callId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce773';
const plan = { type: 'plan', runId, text: 'Create a rectangle' };
const call = { type: 'tool_call', runId, callId, name: 'create_shape', args: { parentId: 1, kind: 'rect', rect: [40, 40, 60, 60] } };
const result = { type: 'tool_result', runId, callId };
const done = { type: 'done', runId, steps: 1 };
const encode = (...events: object[]) => new TextEncoder().encode(events.map((event) => JSON.stringify(event) + '\n').join(''));
const button = readFileSync(join(import.meta.dirname, '../../fixtures/button.vbie.json'));
const editorBlock = { version: 1 as const, selection: [], view: initialUi.camera };
const picked = vi.hoisted(() => ({ openFile: vi.fn() }));
vi.mock('../src/io/files', async (load) => ({ ...(await load<typeof import('../src/io/files')>()), openFile: picked.openFile }));

/** Picks a model from the composer's model menu (DeepSeek ones under the DeepSeek row). */
function pickModel(model: 'mock' | 'deepseek-flash' | 'deepseek-v4-pro') {
  fireEvent.click(screen.getByRole('button', { name: 'AI model' }));
  if (model === 'mock') {
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Offline demo' }));
    return;
  }
  fireEvent.click(screen.getByRole('menuitem', { name: /^DeepSeek/ }));
  fireEvent.click(screen.getByRole('menuitemradio', { name: model === 'deepseek-flash' ? 'DeepSeek Flash' : 'DeepSeek V4 Pro' }));
}

describe('AI draft in the editor', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
    picked.openFile.mockReset();
    core?.free();
    core = undefined;
  });

  async function begin(stream?: BodyInit, document?: Uint8Array, state: Partial<UiState> = {}, responses = 1) {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(new Response(stream ?? encode(plan, call, result, done)));
    for (let index = 0; index < responses; index++) fetcher.mockResolvedValueOnce(new Response(null, { status: 204 }));
    // AI Settings asks the gateway about the agent apps on this computer; that goes apart from the run queue above.
    const localAgents = vi.fn<typeof fetch>(async () => Response.json({ agents: [
      { provider: 'claude', installed: true, loggedIn: true, defaultEfforts: ['low', 'max'], models: [{ id: 'opus', label: 'Opus', efforts: ['low', 'high'] },
        { id: 'sonnet', label: 'Sonnet' }, { id: 'claude-opus-4-8', label: 'Opus 4.8', older: true, note: 'Requires usage credits' }] },
      { provider: 'codex', installed: true, loggedIn: true, models: [{ id: 'gpt-6-astra', label: 'GPT-6-Astra' }] },
      { provider: 'gemini', installed: false, loggedIn: false },
    ] }));
    vi.stubGlobal('fetch', ((input, init) => (String(input).endsWith('/v1/agent/local') ? localAgents : fetcher)(input, init)) as typeof fetch);
    core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
    if (document) core.open(document);
    const before = core.saveJson(editorBlock);
    const ui = createStore({ ...initialUi, ...state });
    const app = render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('tab', { name: 'AI Agent' }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    return { core, app, ui, fetcher, before };
  }

  it('refuses a prompt over the gateway limit visibly instead of cutting it', async () => {
    const { fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    fireEvent.change(prompt, { target: { value: 'x'.repeat(8193) } });
    expect(prompt.value).toHaveLength(8193);
    expect(screen.getByText('The prompt is 8,193 characters; the limit is 8,192. Shorten it to send.').getAttribute('role')).toBe('status');
    expect(screen.getByRole('button', { name: 'Generate draft' }).hasAttribute('disabled')).toBe(true);
    fireEvent.keyDown(prompt, { key: 'Enter' });
    expect(fetcher).toHaveBeenCalledTimes(2);
    fireEvent.change(prompt, { target: { value: 'x'.repeat(8192) } });
    expect(screen.getByRole('button', { name: 'Generate draft' }).hasAttribute('disabled')).toBe(false);
  });

  it('shows prompt checks and leaves an unverified draft open for manual review', async () => {
    const checklist = { parts: 'Rectangle body', timeline: 'Static', states: 'None',
      checks: [{ label: 'Matches the reference', status: 'unverified' }] };
    const payload = encode(plan, call, result, { type: 'checklist', runId, checklist }, done);
    const { core } = await begin(new ReadableStream({ start(controller) {
      controller.enqueue(payload);
      controller.close();
    } }));
    await screen.findByRole('button', { name: 'Accept' });
    expect(screen.getByText('Draft checklist')).toBeDefined();
    expect(screen.getByRole('list', { name: 'Prompt checks' }).textContent).toBe('Matches the reference · Unverified');
    expect(screen.getByText('Some draft checks still need review. Inspect the checklist and Accept or Reject.')).toBeDefined();
    expect(core.canUndo).toBe(false);
  });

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

  it('generates with the Claude account on this computer without asking for a key', async () => {
    const { fetcher } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    const trigger = screen.getByRole('button', { name: 'AI model' });
    fireEvent.click(trigger);
    await screen.findByRole('menuitem', { name: /^Claude/ }); // rows appear once the gateway answers
    expect([...screen.getByRole('menu', { name: 'Accounts' }).querySelectorAll('button')].map((row) => row.textContent))
      .toEqual(['Claude›', 'ChatGPT›', 'DeepSeek›', 'Offline demo', 'Manage accounts…']);
    fireEvent.mouseEnter(screen.getByRole('menuitem', { name: /^Claude/ }));
    expect(screen.getByRole('menu', { name: 'Claude models' }).textContent).toBe('Default modelOpusSonnetMore models›');
    fireEvent.click(screen.getByRole('menuitem', { name: /More models/ }));
    expect(screen.getByRole('menuitemradio', { name: /^Opus 4.8\s*Requires usage credits$/ })).toBeDefined();
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Default model' }));
    expect(within(screen.getByRole('group', { name: 'Effort' })).getAllByRole('button').map((button) => button.textContent)).toEqual(['Low', 'Max']);
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Opus' }));
    fireEvent.click(within(screen.getByRole('group', { name: 'Effort' })).getByRole('button', { name: 'High' }));
    expect(screen.queryByRole('menu', { name: 'Claude models' })).toBeNull();
    expect(trigger.textContent).toBe('Claude · Opus · High');
    expect(screen.queryByLabelText('DeepSeek API key')).toBeNull();
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('button', { name: 'Accept' });
    expect(fetcher.mock.calls[2]?.[0]).toBe('http://127.0.0.1:8787/v1/agent/byok');
    const body = JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body)) as Record<string, unknown>;
    expect(body).toMatchObject({ provider: 'claude', model: 'opus', effort: 'high', prompt: 'Draw a box', references: [] });
    expect(body).not.toHaveProperty('apiKey');
  });

  it('enhances a draft prompt with the chosen account, lets the user undo it, and reports a failure', async () => {
    const { fetcher } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    fireEvent.change(prompt, { target: { value: 'bóng nảy' } });
    expect((screen.getByRole('button', { name: 'Enhance prompt' }) as HTMLButtonElement).disabled).toBe(true); // offline demo
    fireEvent.click(screen.getByRole('button', { name: 'AI model' }));
    fireEvent.mouseEnter(await screen.findByRole('menuitem', { name: /^Claude/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Opus' }));
    fireEvent.click(within(screen.getByRole('group', { name: 'Effort' })).getByRole('button', { name: 'High' }));

    fetcher.mockResolvedValueOnce(Response.json({ prompt: '## Goal\n- A red ball bounces' }));
    fireEvent.click(screen.getByRole('button', { name: 'Enhance prompt' }));
    await waitFor(() => expect(prompt.value).toBe('## Goal\n- A red ball bounces'));
    const call = fetcher.mock.calls.at(-1)!;
    expect(String(call[0])).toBe('http://127.0.0.1:8787/v1/agent/enhance');
    expect(JSON.parse(String(call[1]?.body))).toEqual({ provider: 'claude', model: 'opus', effort: 'high', prompt: 'bóng nảy',
      context: 'Artboard 400×400. The artboard is empty.' });
    fireEvent.click(screen.getByRole('button', { name: 'Undo enhance' }));
    expect(prompt.value).toBe('bóng nảy');

    fetcher.mockResolvedValueOnce(Response.json({ error: 'cliFailed', detail: 'Not logged in' }, { status: 502 }));
    fireEvent.click(screen.getByRole('button', { name: 'Enhance prompt' }));
    expect((await screen.findByText(/Not logged in/)).textContent).toBe('The agent app stopped with an error. Not logged in');
    expect(prompt.value).toBe('bóng nảy');
  });

  it('opens attached and sent references full size, with frame paging for videos', async () => {
    const { fetcher } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    fireEvent.click(screen.getByRole('button', { name: 'AI model' }));
    fireEvent.mouseEnter(await screen.findByRole('menuitem', { name: /^Claude/ }));
    fireEvent.click(screen.getByRole('menuitemradio', { name: 'Default model' }));
    fireEvent.keyDown(window, { key: 'Escape' });
    const frames = [0, 0.5].map((time) => ({ image: `data:image/jpeg;base64,/9j/${time}`, time }));
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({ name: 'clip.mp4', frames });
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      fireEvent.paste(prompt, { clipboardData: { files: [new File(['v'], 'clip.mp4', { type: 'video/mp4' })], getData: () => '' } });
      fireEvent.click(await screen.findByRole('button', { name: 'View clip.mp4' }));
      const viewer = screen.getByRole('dialog', { name: 'Reference clip.mp4' });
      expect(within(viewer).getByRole('img').getAttribute('src')).toBe('data:image/jpeg;base64,/9j/0');
      fireEvent.keyDown(window, { key: 'ArrowRight' });
      expect(within(viewer).getByRole('img').getAttribute('src')).toBe('data:image/jpeg;base64,/9j/0.5');
      expect(viewer.textContent).toContain('2/2');
      fireEvent.keyDown(window, { key: 'Escape' });
      expect(screen.queryByRole('dialog', { name: 'Reference clip.mp4' })).toBeNull();
      expect(screen.getByRole('textbox', { name: 'Describe an edit' })).toBeDefined(); // Escape did not cancel anything else

      fireEvent.change(prompt, { target: { value: 'Match this motion' } });
      fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
        .mockResolvedValueOnce(new Response(null, { status: 204 }));
      fireEvent.click(screen.getByRole('button', { name: /^Generate/ }));
      fireEvent.click(await screen.findByRole('button', { name: 'View clip.mp4' }));
      expect(screen.getByRole('dialog', { name: 'Reference clip.mp4' })).toBeDefined();
      fireEvent.click(screen.getByRole('button', { name: 'Close preview' }));
      expect(screen.queryByRole('dialog')).toBeNull();
    } finally {
      prepare.mockRestore();
    }
  });

  it('remembers a DeepSeek key locally and uses the selected model to generate a draft', async () => {
    const { app, fetcher } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    pickModel('deepseek-v4-pro');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save key on this browser' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Design' }));
    fireEvent.click(screen.getByRole('tab', { name: 'AI Agent' }));
    fireEvent.click(screen.getByRole('button', { name: /^AI settings/ }));
    const dialog = screen.getByRole('dialog', { name: 'AI Settings' });
    expect(dialog).toBeDefined();
    expect((screen.getByLabelText('DeepSeek API key') as HTMLInputElement).value).toBe('local-test-key');
    expect(screen.getByRole('button', { name: 'AI model' }).textContent).toBe('DeepSeek V4 Pro');
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('button', { name: 'Accept' });
    expect(fetcher.mock.calls[2]?.[0]).toBe('http://127.0.0.1:8787/v1/agent/deepseek');
    expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body))).toMatchObject({
      model: 'deepseek-v4-pro', provider: 'deepseek', apiKey: 'local-test-key', references: [],
    });
    expect(String(fetcher.mock.calls[3]?.[1]?.body)).not.toContain('local-test-key');
    app.unmount();
  });

  it('pastes an image into the prompt, switches to Flash, and keeps the draft text', async () => {
    await begin();
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    expect(prompt.value).toBe('');
    fireEvent.change(prompt, { target: { value: 'Draw a box' } });
    const image = new File(['image'], 'clipboard.png', { type: 'image/png' });
    let finish: (reference: references.AgentReference) => void = () => {};
    const pending = new Promise<references.AgentReference>((resolve) => { finish = resolve; });
    const prepare = vi.spyOn(references, 'prepareReference').mockReturnValue(pending);
    try {
      const paste = { clipboardData: { files: [], items: [{ kind: 'file', type: 'image/png', getAsFile: () => image }] } };
      fireEvent.paste(prompt, paste);
      fireEvent.paste(prompt, paste);
      expect(prepare).toHaveBeenCalledTimes(1);
      finish({ name: 'clipboard.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }] });
      await screen.findByRole('button', { name: 'Remove clipboard.png' });
      expect(prepare).toHaveBeenCalledWith(image, expect.any(AbortSignal));
      expect(screen.getByRole('button', { name: 'AI model' }).textContent).toBe('DeepSeek Flash');
      expect(prompt.value).toBe('Draw a box');
    } finally {
      prepare.mockRestore();
    }
  });

  it('does not auto-run on paste and repairs + auto-applies when clicking Generate & apply', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    const [shape] = core.tree()?.children ?? [];
    if (!shape) throw new Error('missing shape');
    const before = core.shape(shape.id).box;
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    expect(screen.queryByLabelText('Auto-apply result with references')).toBeNull();
    const image = new File(['image'], 'reference.png', { type: 'image/png' });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: image.name, frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    const secondCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const failure = { ...call, name: 'set_property', args: { id: shape.id, key: 'height', value: 85 } };
    const repair = { ...call, callId: secondCall, name: 'apply_commands', args: { commands: [
      { op: 'setSize', ids: [shape.id], height: 85 }, { op: 'addAnimation', name: 'Neon button', duration: 1 },
    ] } };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, failure, result, repair,
      { ...result, callId: secondCall }, { ...done, steps: 2 })))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
      prompt.select();
      fireEvent.paste(prompt, { clipboardData: { files: [image], getData: () => 'Resize and animate this button' } });
      await screen.findByRole('button', { name: 'Remove reference.png' });
      expect(screen.getByLabelText('Auto-apply result with references')).toBeDefined();
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('Animation applied. Undo to revert.');
      expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body))).toMatchObject({
        model: 'deepseek-flash', prompt: 'Resize and animate this button',
        references: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
      });
      expect(JSON.parse(String(fetcher.mock.calls[3]?.[1]?.body))).toMatchObject({
        result: { kind: 'json', value: { error: { message: expect.stringContaining('height') } } },
      });
      expect(core.shape(shape.id).box).not.toEqual(before);
      expect(core.animations().map(({ name }) => name)).toEqual(['Neon button']);
      expect(core.undo()).toBe(true);
      expect(core.animations()).toEqual([]);
      expect(core.shape(shape.id).box).toEqual(before);
    } finally {
      prepare.mockRestore();
    }
  });

  it('ignores Finder filenames when pasting a video and waits for Generate & apply after pasting the prompt', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    fireEvent.change(prompt, { target: { value: '' } });
    const video = new File(['video'], 'demo.mp4', { type: 'video/mp4' });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: video.name, frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', time: 0 }],
    });
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      fireEvent.paste(prompt, { clipboardData: { files: [video], getData: () => 'demo.mp4' } });
      await screen.findByRole('button', { name: 'Remove demo.mp4' });
      expect(screen.getByRole('button', { name: 'AI model' }).textContent).toBe('DeepSeek Flash');
      expect(prompt.value).toBe('');
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.paste(prompt, { clipboardData: { files: [], getData: () => 'Animate this video' } });
      fireEvent.change(prompt, { target: { value: 'Animate this video' } });
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('Animation applied. Undo to revert.');
      expect(fetcher).toHaveBeenCalledTimes(4);
      expect(core.tree()?.children).toHaveLength(2);
    } finally {
      prepare.mockRestore();
    }
  });

  it('attaches media pasted on the panel without auto-running while ignoring password key pastes', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    const keyInput = screen.getByLabelText('DeepSeek API key');
    fireEvent.change(keyInput, { target: { value: 'local-test-key' } });
    const image = new File(['image'], 'panel.png', { type: 'image/png' });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: image.name, frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      fireEvent.paste(keyInput, { clipboardData: { files: [image], getData: () => '' } });
      expect(prepare).not.toHaveBeenCalled();
      const attachButton = screen.getByRole('button', { name: 'Attach' });
      fireEvent.paste(attachButton, { clipboardData: { files: [image], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove panel.png' });
      expect(prepare).toHaveBeenCalledTimes(1);
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('Animation applied. Undo to revert.');
      expect(core.tree()?.children).toHaveLength(2);
    } finally {
      prepare.mockRestore();
    }
  });

  it('tolerates a failed read tool during DeepSeek recovery but fails an unrecovered edit error', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const secondCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const thirdCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce775';
    const badRead = { ...call, callId: secondCall, name: 'get_animation', args: { id: 999 } };
    const check = { ...call, callId: thirdCall, name: 'validate', args: {} };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result,
      badRead, { ...result, callId: secondCall },
      check, { ...result, callId: thirdCall }, { ...done, steps: 3 })))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(core.tree()?.children).toHaveLength(2);

    const badEdit = { ...call, name: 'set_property', args: { id: 2, key: 'height', value: 90 } };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, badEdit, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('alert');
    expect(screen.getByRole('alert').textContent).toContain('Shape has no property');
  });

  it('includes actionable boolChange hints and preserves valid edits for review on a late edit error', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const secondCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const thirdCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce775';
    const badListener = { ...call, callId: secondCall, name: 'apply_commands', args: { commands: [
      { op: 'create', object: { type: 'StateMachine', id: 100, props: { name: 'SM' }, children: [
        { type: 'StateMachineLayer', id: 101, props: { name: 'L' }, children: [
          { type: 'EntryState', id: 102, props: { x: 80, y: 60 } },
          { type: 'AnyState', id: 103, props: { x: 80, y: 160 } },
          { type: 'ExitState', id: 104, props: { x: 560, y: 60 } },
        ] },
        { type: 'BoolInput', id: 105, props: { name: 'pressed' } },
      ] } },
      { op: 'addListener', stateMachineId: 100, targetId: 2, actions: [{ type: 'setBool', inputId: 105, change: 'true' }] },
    ] } };
    const check = { ...call, callId: thirdCall, name: 'validate', args: {} };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result,
      badListener, { ...result, callId: secondCall },
      check, { ...result, callId: thirdCall }, { ...done, steps: 3 })))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    const accept = await screen.findByRole('button', { name: 'Accept' });
    await screen.findByText(/Draft ready with a warning:.*boolChange/);
    const uploadedError = JSON.parse(String(fetcher.mock.calls[4]?.[1]?.body));
    expect(uploadedError).toMatchObject({
      result: { kind: 'json', value: { error: { hint: expect.stringContaining('setTrue') } } },
    });
    expect(uploadedError.result.value.error.hint).toContain('setFalse');
    expect(uploadedError.result.value.error.hint).toContain('toggle');
    fireEvent.click(accept);
    expect(core.tree()?.children).toHaveLength(2);
    expect(core.undo()).toBe(true);
    expect(core.tree()?.children).toHaveLength(1);
  });

  it('opens Accept/Reject review instead of auto-applying or discarding when stepLimitReached is true', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const image = new File(['image'], 'limit.png', { type: 'image/png' });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: image.name, frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, { ...done, stepLimitReached: true })))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      fireEvent.paste(prompt, { clipboardData: { files: [image], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove limit.png' });
      fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      const accept = await screen.findByRole('button', { name: 'Accept' });
      await screen.findByText('Reached the step limit. Review the draft on canvas and Accept or Reject.');
      expect(core.tree()?.children).toHaveLength(2);
      fireEvent.click(accept);
      expect(core.undo()).toBe(true);
      expect(core.tree()?.children).toHaveLength(1);
    } finally {
      prepare.mockRestore();
    }
  });

  it.each([['the default Roboto', 0], ['a style font over 1 MiB', 1_200_000]])('embeds %s when DeepSeek runs addText without fontId', async (_, size) => {
    const roboto = readFileSync(join(import.meta.dirname, '../src/assets/Roboto-Regular.ttf'));
    if (size > 0) saveStyle({ font: { name: 'Brand', bytes: Buffer.concat([roboto, Buffer.alloc(size)]).toString('base64') } });
    onTestFinished(() => saveStyle({ font: null }));
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Reject' }));
    expect(core.fonts()).toEqual([]);
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const addTextCall = { ...call, name: 'apply_commands', args: { commands: [
      { op: 'addText', parentId: 1, rect: [20, 20, 160, 40], text: 'Neon' },
    ] } };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, addTextCall, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
    expect(core.fonts()).toHaveLength(1);
    const [textNode] = core.queryNodes({ typeName: 'Text' });
    expect(textNode).toBeDefined();
    expect(core.text(textNode!.id).runs[0]?.fontId).toBe(core.fonts()[0]?.id);
    expect(core.undo()).toBe(true);
    expect(core.fonts()).toEqual([]);
    expect(core.queryNodes({ typeName: 'Text' })).toEqual([]);
  });

  it('never auto-runs when re-pasting prompt text with an attached reference until Generate & apply is clicked', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    fireEvent.change(prompt, { target: { value: '' } });
    const image = new File(['image'], 'ref.png', { type: 'image/png' });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: image.name, frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      fireEvent.paste(prompt, { clipboardData: { files: [image], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove ref.png' });
      fireEvent.paste(prompt, { clipboardData: { files: [], getData: () => 'Draw a box' } });
      fireEvent.change(prompt, { target: { value: 'Draw a box' } });
      prompt.select();
      fireEvent.paste(prompt, { clipboardData: { files: [], getData: () => 'Draw a box' } });
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('Animation applied. Undo to revert.');
      expect(fetcher).toHaveBeenCalledTimes(4);
      expect(core.tree()?.children).toHaveLength(2);
    } finally {
      prepare.mockRestore();
    }
  });

  it('rejects the draft and restores the exact document without a history entry', async () => {
    const { core, before } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    expect(core.tree()?.children).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(core.tree()?.children).toEqual([]);
    expect(core.canUndo).toBe(false);
    expect(core.canRedo).toBe(false);
    expect(core.saveJson(editorBlock)).toBe(before);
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
    chooseMenu('File', 'Open…');
    await waitFor(() => expect(core.stateMachines().map(({ name }) => name)).toEqual(['Button']));
    expect(rollback.mock.invocationCallOrder[0]).toBeLessThan(open.mock.invocationCallOrder[0]!);
    expect(screen.queryByRole('button', { name: 'Accept' })).toBeNull();
  });

  it('preserves a ready draft during Preview, timeline Play, Design tab switches, and supports Compare', async () => {
    const { core, ui } = await begin(undefined, button);
    await screen.findByRole('button', { name: 'Accept' });
    const rollback = vi.spyOn(core, 'rollback');

    // Compare Before / After toggle works without rolling back.
    const compare = screen.getByRole('button', { name: 'Compare Before' });
    fireEvent.click(compare);
    expect(screen.getByRole('img', { name: 'Before draft preview' })).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Showing Before' }));
    expect(screen.getByRole('img', { name: 'Draft preview' })).toBeDefined();

    // Switching to the Design tab and back preserves the ready draft.
    fireEvent.click(screen.getByRole('tab', { name: 'Design' }));
    expect(rollback).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: 'Split' })).toBeNull();
    fireEvent.click(screen.getByRole('tab', { name: /AI Agent/ }));
    expect(screen.getByRole('button', { name: 'Accept' })).toBeDefined();

    // Playing timeline animation does not cancel the ready draft.
    act(() => ui.set({ mode: 'animate', playing: true, time: 0.25 }));
    expect(rollback).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Accept' })).toBeDefined();

    // Entering Preview plays the live draft State Machine and exiting Preview returns to Accept/Reject!
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(core.playing).toBe(true);
    expect(rollback).not.toHaveBeenCalled();
    expect((screen.getByRole('tab', { name: /AI Agent/, hidden: true }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByRole('tab', { name: /AI Agent/, hidden: true }).closest('.design')?.querySelector('.agent-tabpanel')?.hasAttribute('inert')).toBe(true);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(core.playing).toBe(false);
    expect(rollback).not.toHaveBeenCalled();
    expect(screen.getByRole('button', { name: 'Accept' })).toBeDefined();
  });

  /** A run on the button file that made one edit and is still going; `more` sends its next events. */
  async function running(state: Partial<UiState> = {}) {
    let stream!: ReadableStreamDefaultController<Uint8Array>;
    const app = await begin(new ReadableStream({ start(c) { stream = c; c.enqueue(encode(plan, call, result)); } }), button, state);
    const count = () => app.core.tree()?.children.length ?? 0;
    await waitFor(() => expect(count()).toBe(3)); // the button has two layers of its own
    app.fetcher.mockResolvedValue(new Response(null, { status: 204 }));
    const second = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const more = async (...events: object[]) => {
      stream.enqueue(encode({ ...call, callId: second }, { ...result, callId: second }, ...events));
      await waitFor(() => expect(count()).toBe(4));
    };
    return { ...app, more, end: () => stream.close(), rollback: vi.spyOn(app.core, 'rollback') };
  }

  it('keeps a running draft through Animate, Design and the inspector tabs', async () => {
    const { ui, more, rollback } = await running();
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(ui.get().mode).toBe('animate');
    fireEvent.click(screen.getByRole('tab', { name: 'Design' }));
    fireEvent.click(screen.getByRole('button', { name: 'Design' }));
    expect(ui.get().mode).toBe('design');
    await more({ ...done, steps: 2 });
    fireEvent.click(screen.getByRole('tab', { name: /AI Agent/ }));
    expect(await screen.findByRole('button', { name: 'Accept' })).toBeDefined();
    expect(rollback).not.toHaveBeenCalled();
  });

  it('opens Animate during a run without adding an animation of its own', async () => {
    let stream!: ReadableStreamDefaultController<Uint8Array>;
    const { core, ui } = await begin(new ReadableStream({ start(c) { stream = c; c.enqueue(encode(plan, call, result)); } }),
      undefined, {}, 2);
    await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(ui.get().mode).toBe('animate');
    expect(core.animations()).toEqual([]);
    const second = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    stream.enqueue(encode({ ...call, callId: second }, { ...result, callId: second }));
    await waitFor(() => expect(core.tree()?.children).toHaveLength(2));
    expect(ui.get().mode).toBe('animate');
    stream.enqueue(encode({ ...done, steps: 2 }));
    stream.close();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    expect(ui.get().mode).toBe('design'); // the accepted draft has no animation
  });

  it('keeps the draft when chat text is copied or a held Escape leaves Preview', async () => {
    const { core, ui, rollback } = await running();
    fireEvent.copy(document.body, { clipboardData: { setData: vi.fn() } });
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(core.playing).toBe(true);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(ui.get().preview).toBe(false);
    fireEvent.keyDown(window, { key: 'Escape', repeat: true });
    expect(rollback).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(rollback).toHaveBeenCalledTimes(1);
  });

  it('stays in the mode the user opened when a run is stopped', async () => {
    const { ui } = await running();
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(ui.get().mode).toBe('animate');
  });

  it('previews a running draft, restarts the preview on each edit and keeps the chat in view', async () => {
    const { core, ui, more, end, rollback } = await running();
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(core.playing).toBe(true);
    expect(screen.getByRole('tab', { name: /AI Agent/ }).getAttribute('aria-selected')).toBe('true');
    expect(screen.getByRole('tab', { name: 'State Machine', hidden: true }).closest('.bottom-panel')?.hasAttribute('inert')).toBe(false);
    await more();
    expect(ui.get().preview).toBe(true);
    expect(core.playing).toBe(true);
    end();
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(ui.get().preview).toBe(false);
    expect(rollback).toHaveBeenCalledTimes(0);
  });

  it('applies a run that finishes during Preview and records it in the chat', async () => {
    const { core, ui, fetcher } = await begin(undefined, button);
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'reference.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    let stream!: ReadableStreamDefaultController<Uint8Array>;
    fetcher.mockResolvedValueOnce(new Response(new ReadableStream({ start(c) { stream = c; c.enqueue(encode(plan)); } })))
      .mockResolvedValue(new Response(null, { status: 204 }));
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      const image = new File(['image'], 'reference.png', { type: 'image/png' });
      fireEvent.paste(prompt, { clipboardData: { files: [image], getData: () => 'Draw a box' } });
      await screen.findByRole('button', { name: 'Remove reference.png' });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await waitFor(() => expect(fetcher).toHaveBeenCalledTimes(3));
      fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
      stream.enqueue(encode(call, result, done));
      stream.close();
      await waitFor(() => expect(core.tree()?.children).toHaveLength(4));
      await waitFor(() => expect(screen.getByRole('tab', { name: 'Design' }).getAttribute('aria-selected')).toBe('true'));
      expect(ui.get().preview).toBe(true);
      expect(core.playing).toBe(true);
      fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
      expect(screen.getByText('Animation applied. Undo to revert.')).toBeDefined();
      act(() => { core.undo(); });
      expect(core.tree()?.children).toHaveLength(3);
    } finally {
      prepare.mockRestore();
    }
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

  it('shows a new draft animation in the timeline and restores the previous choice on Reject', async () => {
    const animation = { ...call, name: 'apply_commands', args: { commands: [{ op: 'addAnimation', name: 'Draft motion', duration: 1 }] } };
    const packet = encode(plan, animation, result, done);
    const { core, ui } = await begin(new ReadableStream({ start(c) { c.enqueue(packet); c.close(); } }), button, { mode: 'animate' });
    await screen.findByRole('button', { name: 'Accept' });
    const draft = core.animations().find(({ name }) => name === 'Draft motion');
    expect(ui.get().animation).toBe(draft?.id);
    expect(screen.getByRole('tab', { name: 'Draft motion' }).getAttribute('aria-selected')).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    expect(ui.get().animation).toBe(core.animations()[0]?.id);
    expect(core.animations().some(({ name }) => name === 'Draft motion')).toBe(false);
  });

  it('refreshes a static preview after edits that follow a render', async () => {
    const secondId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const thirdId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce775';
    const packet = encode(plan, call, result,
      { ...call, callId: secondId, name: 'render_frame', args: { width: 128, height: 128 } }, { ...result, callId: secondId },
      { ...call, callId: thirdId, args: { ...call.args, rect: [180, 180, 60, 60] } }, { ...result, callId: thirdId },
      { ...done, steps: 3 });
    const { core } = await begin(new ReadableStream({ start(c) { c.enqueue(packet); c.close(); } }), undefined, {}, 3);
    await screen.findByRole('button', { name: 'Accept' });
    const rendered = Buffer.from(core.renderFrame(128, 128)).toString('base64');
    expect(screen.getByRole('img', { name: 'Draft preview' }).getAttribute('src')).toBe(`data:image/png;base64,${rendered}`);
  });

  it('uses the animation named by the strip when a draft creates multiple animations', async () => {
    const nextId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const packet = encode(plan, { ...call, name: 'apply_commands', args: { commands: [
      { op: 'addAnimation', name: 'Idle', duration: 1 }, { op: 'addAnimation', name: 'Pressed', duration: 1 },
    ] } }, result, { ...call, callId: nextId, name: 'render_strip', args: {
      animation: 3, from: 0, to: 1, count: 3, width: 128, height: 128,
    } }, { ...result, callId: nextId }, { ...done, steps: 2 });
    await begin(new ReadableStream({ start(c) { c.enqueue(packet); c.close(); } }), undefined, {}, 2);
    await screen.findByRole('button', { name: 'Accept' });
    expect(screen.getByRole('tab', { name: 'Pressed' }).getAttribute('aria-selected')).toBe('true');
  });

  it('does not self-cancel a draft when the agent deletes its own animation and recreates another', async () => {
    const secondId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const thirdId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce775';
    const firstAnim = { ...call, name: 'apply_commands', args: { commands: [
      { op: 'create', object: { type: 'Animation', id: 50, props: { name: 'First', duration: 1 } } },
    ] } };
    const deleteAnim = { ...call, callId: secondId, name: 'apply_commands', args: { commands: [
      { op: 'deleteAnimation', id: 50 },
    ] } };
    const secondAnim = { ...call, callId: thirdId, name: 'apply_commands', args: { commands: [
      { op: 'addAnimation', name: 'Second', duration: 1 },
    ] } };
    const packet = encode(
      plan,
      firstAnim, result,
      deleteAnim, { ...result, callId: secondId },
      secondAnim, { ...result, callId: thirdId },
      { ...done, steps: 3 },
    );
    const { core } = await begin(new ReadableStream({ start(c) { c.enqueue(packet); c.close(); } }), undefined, {}, 3);
    const accept = await screen.findByRole('button', { name: 'Accept' });
    fireEvent.click(accept);
    expect(core.animations().map(({ name }) => name)).toEqual(['Second']);
    expect(core.undo()).toBe(true);
    expect(core.animations()).toEqual([]);
  });

  it('pastes and attaches up to 5 reference images (or 1 video + 1 image) with unique names without overwriting prior images', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });

    const prepare = vi.spyOn(references, 'prepareReference').mockImplementation(async (file) => ({
      name: file.name,
      frames: file.type.startsWith('video/')
        ? [0, 1, 2, 3].map((time) => ({ image: 'data:image/jpeg;base64,/9j/AA==', time }))
        : [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    }));

    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));

    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      const shot1 = new File(['a'], 'shot.png', { type: 'image/png' });
      const shot2 = new File(['b'], 'shot.png', { type: 'image/png' });
      const hover = new File(['c'], 'hover.png', { type: 'image/png' });
      const press = new File(['d'], 'press.png', { type: 'image/png' });
      const extra5 = new File(['e'], 'extra5.png', { type: 'image/png' });
      const extra6 = new File(['f'], 'extra6.png', { type: 'image/png' });

      fireEvent.paste(prompt, { clipboardData: { files: [shot1], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove shot.png' });

      fireEvent.paste(prompt, { clipboardData: { files: [shot2], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove shot (2).png' });

      fireEvent.paste(prompt, { clipboardData: { files: [hover, press], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove hover.png' });
      await screen.findByRole('button', { name: 'Remove press.png' });
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(4);

      fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('Animation applied. Undo to revert.');
      expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body)).references).toHaveLength(4);
      expect(core.tree()?.children).toHaveLength(2);

      // Sending moves the prompt and its attachments into the thread, like a chat message.
      expect(screen.queryByRole('list', { name: 'References' })).toBeNull();
      expect((prompt as HTMLTextAreaElement).value).toBe('');
      expect(screen.getAllByRole('list', { name: 'Attached references' }).at(-1)!.textContent)
        .toBe('shot.pngshot (2).pnghover.pngpress.png');

      fireEvent.paste(prompt, { clipboardData: { files: [shot1, hover, press], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove press.png' });
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(3);

      fireEvent.paste(prompt, { clipboardData: { files: [extra5, shot2], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove extra5.png' });
      await screen.findByRole('button', { name: 'Remove shot (2).png' });
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(5);

      fireEvent.paste(prompt, { clipboardData: { files: [extra6], getData: () => '' } });
      await screen.findByText(/5 reference frames/);
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(5);

      for (const label of ['Remove shot.png', 'Remove hover.png', 'Remove press.png', 'Remove extra5.png', 'Remove shot (2).png']) {
        fireEvent.click(screen.getByRole('button', { name: label }));
      }
      const video = new File(['v'], 'demo.mp4', { type: 'video/mp4' });
      fireEvent.paste(prompt, { clipboardData: { files: [video, shot1], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove demo.mp4' });
      await screen.findByRole('button', { name: 'Remove shot.png' });
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(2);

      fireEvent.paste(prompt, { clipboardData: { files: [shot2], getData: () => '' } });
      await screen.findByText(/5 reference frames/);
      expect(screen.getByRole('list', { name: 'References' }).querySelectorAll('li')).toHaveLength(2);
    } finally {
      prepare.mockRestore();
    }
  });

  it('streams what the agent says and does, and lists no raw changes afterwards', async () => {
    const { fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    let stream!: ReadableStreamDefaultController<Uint8Array>;
    fetcher.mockResolvedValueOnce(new Response(new ReadableStream({ start(c) { stream = c; c.enqueue(encode(plan)); } })))
      .mockResolvedValue(new Response(null, { status: 204 }));
    const says = (channel: string, text: string) => stream.enqueue(encode({ type: 'delta', runId, channel, text }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a fox' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));

    const live = await screen.findByLabelText('Live progress');
    expect(live.textContent).toContain('Working…');
    says('reasoning', 'A fox needs a tail.');
    await waitFor(() => expect(live.textContent).toContain('A fox needs a tail.'));
    says('assistant', 'Giờ vẽ ');
    says('assistant', 'cái đuôi.');
    await waitFor(() => expect(live.textContent).toContain('Giờ vẽ cái đuôi.'));
    expect(live.textContent).not.toContain('needs a tail');

    stream.enqueue(encode(call, result)); // the step takes the words into the history
    const history = await screen.findByRole('list', { name: 'Step history' });
    await waitFor(() => expect(history.textContent).toMatch(/Giờ vẽ cái đuôi\.#1Create shape/));
    expect(live.textContent).toContain('Working…');

    stream.enqueue(encode(done));
    stream.close();
    await screen.findByRole('button', { name: 'Accept' });
    expect(screen.queryByLabelText('Live progress')).toBeNull();
    expect(screen.queryByText(/^\d+ changes?$/)).toBeNull();
    expect(screen.getAllByText('Giờ vẽ cái đuôi.')).toHaveLength(1);
  });

  it('shows a live Step history log directly and preserves it after failure until cleared', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    const existingCount = core.tree()?.children.length ?? 0;
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });

    const secondCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const badHeight = { ...call, callId: secondCall, name: 'set_property', args: { id: 2, key: 'height', value: 80 } };
    fetcher.mockResolvedValueOnce(new Response(encode(
      plan,
      call,
      result,
      badHeight,
      { ...result, callId: secondCall },
      { type: 'error', runId, code: 'plannerTimeout' },
    )))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));

    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toBe('The planner took too long. Try again.');
    expect(core.tree()?.children).toHaveLength(existingCount);

    const history = screen.getByRole('list', { name: 'Step history' });
    expect(history.closest('details')).toBeNull();
    expect(history.textContent).toContain('#1');
    expect(history.textContent).toContain('Create shape');
    expect(history.textContent).toContain('#2');
    expect(history.textContent).toContain('Set property');
    expect(history.textContent).toContain('Shape has no property "height"');
    expect(history.textContent).toContain('Run failed');
    expect(history.textContent).not.toContain('The planner took too long. Try again.');

    fireEvent.click(screen.getByRole('button', { name: 'New chat' }));
    expect(screen.queryByRole('list', { name: 'Step history' })).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('expands the AI Agent chat width to 420px, supports separator resize/reset and saved width persistence', async () => {
    localStorage.setItem('vbie.ai.panel-width', '510');
    const { app } = await begin();
    await screen.findByRole('button', { name: 'Accept' });
    const root = app.container.querySelector('.app') as HTMLElement;
    expect(root.style.getPropertyValue('--inspector-w')).toBe('510px');

    const separator = screen.getByRole('separator', { name: 'Resize AI Agent panel' });
    fireEvent.doubleClick(separator);
    expect(root.style.getPropertyValue('--inspector-w')).toBe('420px');
    expect(localStorage.getItem('vbie.ai.panel-width')).toBe('420');

    vi.stubGlobal('innerWidth', 1200);
    Object.defineProperty(separator, 'setPointerCapture', { value: vi.fn(), configurable: true });
    Object.defineProperty(separator, 'releasePointerCapture', { value: vi.fn(), configurable: true });
    fireEvent.pointerDown(separator, { pointerId: 1, clientX: 780 });
    fireEvent.pointerMove(separator, { pointerId: 1, clientX: 640 });
    fireEvent.pointerUp(separator, { pointerId: 1, clientX: 640 });
    expect(root.style.getPropertyValue('--inspector-w')).toBe('560px');
    expect(localStorage.getItem('vbie.ai.panel-width')).toBe('560');

    fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Design' }));
    expect(root.style.getPropertyValue('--inspector-w')).toBe('');
    expect(screen.queryByRole('separator', { name: 'Resize AI Agent panel' })).toBeNull();
  });

  it('hides the empty starter card when idle, attaches dropped images without auto-running, keeps Shift+Enter for new lines and sends on Enter', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    fireEvent.click(screen.getByRole('button', { name: 'New chat' }));
    expect(screen.queryByText('Describe an animation or attach images/video')).toBeNull();
    const prompt = screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    fireEvent.change(prompt, { target: { value: 'Animate a bouncing ball' } });
    expect(prompt.value).toBe('Animate a bouncing ball');
    expect(fetcher).toHaveBeenCalledTimes(2);

    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'dropped.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const form = prompt.closest('form')!;
      const image = new File(['img'], 'dropped.png', { type: 'image/png' });
      fireEvent.drop(form, { dataTransfer: { files: [image], types: ['Files'] } });
      await screen.findByRole('button', { name: 'Remove dropped.png' });
      expect(fetcher).toHaveBeenCalledTimes(2);

      fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
      fireEvent.keyDown(prompt, { key: 'Enter', shiftKey: true });
      expect(fetcher).toHaveBeenCalledTimes(2);
      fireEvent.keyDown(prompt, { key: 'Enter' });
      expect(prompt.value).toBe('');
      await screen.findByText('Animation applied. Undo to revert.');
      expect(fetcher).toHaveBeenCalledTimes(4);
      expect(core.tree()?.children).toHaveLength(2);
    } finally {
      prepare.mockRestore();
    }
  });

  it('gates reference tools on attached stills, executes trace_reference against real WASM in 1 Undo, and caps at 4 reference edits', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });

    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    const withoutStill = JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body)) as { allowedTools: string[] };
    expect(withoutStill.allowedTools).not.toContain('trace_reference');
    expect(withoutStill.allowedTools).not.toContain('import_reference_parts');
    expect(withoutStill.allowedTools).not.toContain('import_reference_svg');

    const makeSamplePng = () => {
      const size = 8;
      const raw = new Uint8Array(size * (1 + size * 4));
      for (let y = 2; y < 6; y++) {
        for (let x = 2; x < 6; x++) {
          const at = y * (1 + size * 4) + 1 + x * 4;
          raw[at] = 255; raw[at + 1] = 51; raw[at + 3] = 255;
        }
      }
      const chunk = (type: string, data: Uint8Array) => {
        const buf = new Uint8Array(12 + data.length);
        const view = new DataView(buf.buffer);
        view.setUint32(0, data.length);
        for (let i = 0; i < 4; i++) buf[4 + i] = type.charCodeAt(i);
        buf.set(data, 8);
        let crc = 0xffffffff;
        for (let i = 4; i < 8 + data.length; i++) {
          crc ^= buf[i]!;
          for (let b = 0; b < 8; b++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
        }
        view.setUint32(8 + data.length, (crc ^ 0xffffffff) >>> 0);
        return buf;
      };
      const ihdr = new Uint8Array(13);
      const ihdrView = new DataView(ihdr.buffer);
      ihdrView.setUint32(0, size);
      ihdrView.setUint32(4, size);
      ihdr[8] = 8; ihdr[9] = 6; // 8-bit RGBA
      const parts = [
        Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10),
        chunk('IHDR', ihdr),
        chunk('IDAT', deflateSync(raw)),
        chunk('IEND', new Uint8Array(0)),
      ];
      const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
      let offset = 0;
      for (const p of parts) { out.set(p, offset); offset += p.length; }
      return out;
    };
    const samplePng = makeSamplePng();
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'cat.png',
      frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', source: samplePng }],
    });
    const traceCall = { ...call, name: 'trace_reference', args: { referenceIndex: 0, name: 'Cat', colors: 4 } };
    const badIndexCall = { ...call, callId: '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774', name: 'trace_reference', args: { referenceIndex: 9, name: 'Bad', colors: 4 } };
    fetcher.mockResolvedValueOnce(new Response(encode(
      plan,
      traceCall, result,
      badIndexCall, { ...result, callId: badIndexCall.callId },
      { ...done, steps: 2 },
    )))
      .mockResolvedValueOnce(new Response(null, { status: 204 }))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));

    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      const file = new File([samplePng], 'cat.png', { type: 'image/png' });
      fireEvent.paste(prompt, { clipboardData: { files: [file], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove cat.png' });

      fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Draw a box' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText(/Draft ready with a warning:/);
      const withStill = JSON.parse(String(fetcher.mock.calls[4]?.[1]?.body)) as {
        allowedTools: string[];
        references: Array<{ analysis?: string }>;
      };
      expect(withStill.allowedTools).toContain('trace_reference');
      expect(withStill.allowedTools).toContain('import_reference_parts');
      expect(withStill.allowedTools).not.toContain('import_reference_svg'); // a PNG is no SVG
      expect(withStill.references[0]?.analysis).toMatch(/^Palette: .*Subject: \[/);
      expect(withStill.references[0]!.analysis!.length).toBeLessThanOrEqual(600);

      const uploadedBad = JSON.parse(String(fetcher.mock.calls[6]?.[1]?.body)) as { result: { value: { error?: { message: string } } } };
      expect(uploadedBad.result.value.error?.message).toContain('attached still image');

      fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
      expect(core.tree()?.children.some((node) => node.name === 'Cat')).toBe(true);
      expect(core.undo()).toBe(true);
      expect(core.tree()?.children.some((node) => node.name === 'Cat')).toBe(false);
    } finally {
      prepare.mockRestore();
    }
  });

  it('logs an import_reference_parts upscale warning as a warn step entry', async () => {
    const { fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const size = 8;
    const raw = new Uint8Array(size * (1 + size * 4));
    for (let y = 2; y < 6; y++) {
      for (let x = 2; x < 6; x++) {
        const at = y * (1 + size * 4) + 1 + x * 4;
        raw[at] = 255; raw[at + 1] = 51; raw[at + 3] = 255;
      }
    }
    const chunk = (type: string, data: Uint8Array) => {
      const buf = new Uint8Array(12 + data.length);
      const view = new DataView(buf.buffer);
      view.setUint32(0, data.length);
      for (let i = 0; i < 4; i++) buf[4 + i] = type.charCodeAt(i);
      buf.set(data, 8);
      let crc = 0xffffffff;
      for (let i = 4; i < 8 + data.length; i++) {
        crc ^= buf[i]!;
        for (let b = 0; b < 8; b++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
      }
      view.setUint32(8 + data.length, (crc ^ 0xffffffff) >>> 0);
      return buf;
    };
    const ihdr = new Uint8Array(13);
    const ihdrView = new DataView(ihdr.buffer);
    ihdrView.setUint32(0, size);
    ihdrView.setUint32(4, size);
    ihdr[8] = 8; ihdr[9] = 6;
    const pngParts = [
      Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10),
      chunk('IHDR', ihdr),
      chunk('IDAT', deflateSync(raw)),
      chunk('IEND', new Uint8Array(0)),
    ];
    const samplePng = new Uint8Array(pngParts.reduce((n, p) => n + p.length, 0));
    let offset = 0;
    for (const p of pngParts) { samplePng.set(p, offset); offset += p.length; }
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'tiny.png',
      frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', source: samplePng, subjectSize: [300, 300] }],
    });
    const importCall = {
      ...call,
      name: 'import_reference_parts',
      args: { referenceIndex: 0, name: 'Tiny', fit: { width: 400, height: 400 }, regions: [] },
    };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, importCall, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      fireEvent.paste(prompt, { clipboardData: { files: [new File([samplePng], 'tiny.png', { type: 'image/png' })], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove tiny.png' });
      expect(screen.getByText('Small reference (under 512 px): scaling it up may look blurry.')).toBeTruthy();

      fireEvent.change(prompt, { target: { value: 'Rig it' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await screen.findByText('reference is smaller than its display size; expect blur');
      const warnRow = screen.getByText('reference is smaller than its display size; expect blur').closest('li');
      expect(warnRow?.getAttribute('data-status')).toBe('warn');
    } finally {
      prepare.mockRestore();
    }
  });

  it('imports an attached SVG reference exactly as vectors and offers the SVG tool only then', async () => {
    const { core, fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
    const vector = '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="16" fill="#f4aad6"/></svg>';
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'logo.svg', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg', vector }],
    });
    const svgCall = { ...call, name: 'import_reference_svg', args: { referenceIndex: 0, name: 'Logo' } };
    fetcher.mockResolvedValueOnce(new Response(encode(plan, svgCall, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      fireEvent.paste(prompt, { clipboardData: { files: [new File([vector], 'logo.svg', { type: 'image/svg+xml' })], getData: () => '' } });
      await screen.findByRole('button', { name: 'Remove logo.svg' });
      fireEvent.change(prompt, { target: { value: 'Animate the logo' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate & apply' }));
      await waitFor(() => expect(core.tree()?.children.some((node) => node.name === 'Logo')).toBe(true));
      const body = JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body)) as { allowedTools: string[]; references: unknown[] };
      expect(body.allowedTools).toContain('import_reference_svg');
      expect(body.references).toEqual([{ image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg' }]); // the file stays here
      const uploaded = JSON.parse(String(fetcher.mock.calls[3]?.[1]?.body)) as { result: { value: { report: { paths: number } } } };
      expect(uploaded.result.value.report.paths).toBe(1);
    } finally {
      prepare.mockRestore();
    }
  });

  it('opens AI Settings, manages BYOK key + preferences, tests connection, and sends custom settings', async () => {
    const { fetcher } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));

    chooseMenu('AI', 'AI Settings…');
    expect(screen.getByRole('dialog', { name: 'AI Settings' })).toBeDefined();

    const keyField = screen.getByLabelText('DeepSeek API key') as HTMLInputElement;
    expect(keyField.type).toBe('password');
    fireEvent.click(screen.getByRole('button', { name: 'Show' }));
    expect(keyField.type).toBe('text');
    fireEvent.change(keyField, { target: { value: 'sk-byok-user' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save key on this browser' }));
    expect((screen.getByLabelText('Default AI model') as HTMLSelectElement).value).toBe('deepseek-flash');

    fireEvent.change(screen.getByLabelText('Reasoning effort'), { target: { value: 'high' } });
    fireEvent.click(screen.getByLabelText(/Visual render review/));

    const urlField = screen.getByLabelText('Local gateway URL') as HTMLInputElement;
    fireEvent.change(urlField, { target: { value: 'https://evil.example' } });
    fireEvent.blur(urlField);
    expect(screen.getByRole('alert').textContent).toContain('http://127.0.0.1');

    fireEvent.change(urlField, { target: { value: 'http://127.0.0.1:9797/' } });
    fetcher.mockResolvedValueOnce(new Response(JSON.stringify({ ok: true, deepseekEnabled: true })));
    fireEvent.click(screen.getByRole('button', { name: 'Test connection' }));
    await screen.findByText(/Gateway is online and ready/);

    fireEvent.click(screen.getByRole('button', { name: 'Reset defaults' }));
    expect((screen.getByLabelText('Reasoning effort') as HTMLSelectElement).value).toBe('none');
    expect((screen.getByLabelText('DeepSeek API key') as HTMLInputElement).value).toBe('sk-byok-user');

    fireEvent.change(screen.getByLabelText('Reasoning effort'), { target: { value: 'low' } });
    fireEvent.change(screen.getByLabelText('Local gateway URL'), { target: { value: 'http://localhost:8888' } });
    fireEvent.blur(screen.getByLabelText('Local gateway URL'));

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();

    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Pulse a glow' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    await screen.findByRole('button', { name: 'Accept' });

    expect(fetcher.mock.calls[3]?.[0]).toBe('http://localhost:8888/v1/agent/deepseek');
    expect(JSON.parse(String(fetcher.mock.calls[3]?.[1]?.body))).toMatchObject({
      model: 'deepseek-flash',
      apiKey: 'sk-byok-user',
      reasoningEffort: 'low',
      renderReview: true,
    });
  });

  it('retains multi-turn chat history across runs and remounts, forwards DeepSeek context, and clears cleanly', async () => {
    const { app, core, fetcher, ui } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));

    pickModel('deepseek-flash');
    fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });

    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Create fox' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));

    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Wag tails smoothly' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));

    const thread = app.container.querySelector('.agent-thread')!;
    expect(thread.textContent).toContain('Draw a box');
    expect(thread.textContent).toContain('Create fox');
    expect(thread.textContent).toContain('Wag tails smoothly');
    expect(JSON.parse(String(fetcher.mock.calls[4]?.[1]?.body))).toMatchObject({
      history: [
        { role: 'user', text: 'Create fox' },
        { role: 'assistant', text: 'Applied: Draft accepted. | Edits: Create shape' },
      ],
    });

    app.unmount();
    const remounted = render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('tab', { name: 'AI Agent' }));
    const restoredThread = remounted.container.querySelector('.agent-thread')!;
    expect(restoredThread.textContent).toContain('Create fox');
    expect(restoredThread.textContent).toContain('Wag tails smoothly');

    fireEvent.click(screen.getByRole('button', { name: 'New chat' }));
    expect(remounted.container.querySelector('.agent-turn')).toBeNull();
    expect(screen.getByRole('heading', { name: 'What should we animate?' })).toBeDefined();
    expect(localStorage.getItem('vbie.ai.chat-history')).toBeNull();
  });

  it('supports selection scoping, per-turn checkpoint restore, and canvas reference overlay pinning', async () => {
    const { core, ui, fetcher, before } = await begin();
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    const [rect] = core.tree()?.children ?? [];
    expect(rect).toBeDefined();

    // Select the created shape -> scope pill appears & injects selected ID into prompt
    act(() => ui.set({ selection: [rect!.id] }));
    const scopeCheck = screen.getByRole('checkbox', { name: /Scope to selection: Rectangle 1/ });
    fireEvent.click(scopeCheck);

    // Pin an attached reference image to canvas overlay without mutating document
    const docSnap = core.saveJson(editorBlock);
    const prepare = vi.spyOn(references, 'prepareReference').mockResolvedValue({
      name: 'neon-ref.png', frames: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
    });
    try {
      const prompt = screen.getByRole('textbox', { name: 'Describe an edit' });
      fireEvent.paste(prompt, { clipboardData: { files: [new File(['x'], 'neon-ref.png', { type: 'image/png' })], items: [] } });
      const pinBtn = await screen.findByRole('button', { name: 'Pin' });
      fireEvent.click(pinBtn);
      expect(ui.get().referenceOverlay).toMatchObject({ name: 'neon-ref.png', visible: true, opacity: 0.35 });
      fireEvent.change(screen.getByLabelText('Reference overlay opacity'), { target: { value: '60' } });
      expect(ui.get().referenceOverlay?.opacity).toBe(0.6);
      fireEvent.click(screen.getByRole('button', { name: 'Hide' }));
      expect(ui.get().referenceOverlay?.visible).toBe(false);
      expect(core.saveJson(editorBlock)).toBe(docSnap);
      fireEvent.click(screen.getByRole('button', { name: 'Unpin' }));
      expect(ui.get().referenceOverlay).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Remove neon-ref.png' }));
    } finally {
      prepare.mockRestore();
    }

    // Submit scoped prompt on mock model
    pickModel('mock');
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.change(screen.getByRole('textbox', { name: 'Describe an edit' }), { target: { value: 'Glow brighter' } });
    fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
    expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body)).prompt).toContain(`Scope strictly to selected node IDs: ${rect!.id} (Rectangle 1)`);

    // Restore before first turn undoes both turns cleanly back to `before`
    const restoreButtons = screen.getAllByRole('button', { name: 'Restore before turn' });
    expect(restoreButtons.length).toBeGreaterThanOrEqual(2);
    fireEvent.click(restoreButtons[0]!);
    expect(core.saveJson(editorBlock)).toBe(before);
  });

  it('stops a running draft only from the composer, and copies or retries a past prompt', async () => {
    const { fetcher } = await begin(new ReadableStream({ start(controller) {
      controller.enqueue(encode(plan));
    } }), undefined, {}, 0);
    await screen.findByRole('button', { name: 'Stop' });
    expect(screen.queryByRole('button', { name: 'Cancel draft' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Retry prompt' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
    await screen.findByRole('button', { name: 'Retry prompt' });

    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    fireEvent.click(screen.getByRole('button', { name: 'Copy prompt' }));
    expect(writeText).toHaveBeenCalledWith('Draw a box');
    await screen.findByRole('button', { name: 'Copied' });

    const calls = fetcher.mock.calls.length;
    fetcher.mockResolvedValueOnce(new Response(encode(plan, call, result, done)));
    fetcher.mockResolvedValueOnce(new Response(null, { status: 204 }));
    fireEvent.click(screen.getByRole('button', { name: 'Retry prompt' }));
    await screen.findByRole('button', { name: 'Accept' });
    expect(fetcher.mock.calls.length).toBeGreaterThan(calls);
    expect(screen.getAllByText('Draw a box')).toHaveLength(2);
  });

  it('names no provider in a refusal and shows the provider\'s own words', async () => {
    await begin(encode(plan, { type: 'error', runId, code: 'providerHttp400',
      detail: "Unsupported parameter: 'max_tokens'." }), undefined, {}, 0);
    expect((await screen.findByRole('alert')).textContent)
      .toBe("The model rejected the request (HTTP 400). Unsupported parameter: 'max_tokens'.");
  });

  describe('conversation', () => {
    const ask = { ...call, name: 'ask_user', args: { question: 'Which style?', options: ['Pixel art', 'Hand-drawn'] } };
    const editCall = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce774';
    const edit = [{ ...call, callId: editCall }, { ...result, callId: editCall }];

    async function send(events: object[], uploads: number) {
      const started = await begin();
      fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
      pickModel('deepseek-flash');
      fireEvent.change(screen.getByLabelText('DeepSeek API key'), { target: { value: 'local-test-key' } });
      started.fetcher.mockResolvedValueOnce(new Response(encode(plan, ...events)));
      for (let i = 0; i < uploads; i++) started.fetcher.mockResolvedValueOnce(new Response(null, { status: 204 }));
      fireEvent.change(prompt(), { target: { value: 'Draw a cat' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
      return started;
    }
    const prompt = () => screen.getByRole('textbox', { name: 'Describe an edit' }) as HTMLTextAreaElement;
    const uploaded = (fetcher: ReturnType<typeof vi.fn<typeof fetch>>, index: number) =>
      (JSON.parse(String(fetcher.mock.calls[index]?.[1]?.body)) as { result: unknown }).result;

    it('asks in the chat, takes a suggested answer, and keeps both with the finished draft', async () => {
      const { fetcher } = await send([ask, result, ...edit,
        { type: 'delta', runId, channel: 'assistant', text: 'A pixel cat.' }, { ...done, steps: 2 }], 2);
      const options = await screen.findByRole('group', { name: 'Suggested answers' });
      expect(screen.getByText('Needs your answer')).toBeDefined();
      expect(fetcher).toHaveBeenCalledTimes(3);
      fireEvent.click(within(options).getByRole('button', { name: 'Pixel art' }));
      expect(document.activeElement).toBe(prompt());
      await screen.findByRole('button', { name: 'Accept' });
      expect(uploaded(fetcher, 3)).toEqual({ kind: 'json', value: { answer: 'Pixel art' } });
      const turn = screen.getByRole('region', { name: 'Draft review' });
      expect(turn.textContent).toContain('Which style?Pixel art');
      expect(turn.textContent).toContain('A pixel cat.');
      expect(screen.queryByRole('group', { name: 'Suggested answers' })).toBeNull();
    });

    it('takes a typed answer with Enter', async () => {
      const { fetcher } = await send([ask, result, ...edit, { ...done, steps: 2 }], 2);
      await screen.findByRole('group', { name: 'Suggested answers' });
      expect(prompt().readOnly).toBe(false);
      fireEvent.keyDown(prompt(), { key: 'Escape', isComposing: true });
      expect((screen.getByRole('button', { name: 'Send answer' }) as HTMLButtonElement).disabled).toBe(true);
      fireEvent.change(prompt(), { target: { value: '  Màu nước nhẹ  ' } });
      fireEvent.keyDown(prompt(), { key: 'Enter' });
      expect(prompt().value).toBe('');
      await screen.findByRole('button', { name: 'Accept' });
      expect(uploaded(fetcher, 3)).toEqual({ kind: 'json', value: { answer: 'Màu nước nhẹ' } });
    });

    /** A run whose events the test sends one at a time. */
    async function live(uploads: number) {
      let push!: (...events: object[]) => void;
      const stream = new ReadableStream<Uint8Array>({ start(c) { push = (...events) => c.enqueue(encode(...events)); } });
      const started = await begin(stream, undefined, {}, uploads);
      await act(async () => push(plan));
      return { ...started, push: (...events: object[]) => act(async () => push(...events)) };
    }
    const type = (text: string) => {
      fireEvent.change(prompt(), { target: { value: text } });
      fireEvent.keyDown(prompt(), { key: 'Enter' });
    };

    it('hands a message typed during the run to the agent with its next result', async () => {
      const { fetcher, push } = await live(2);
      await push(call, result);
      await waitFor(() => expect(fetcher).toHaveBeenCalledTimes(2));
      type('Make it red');
      expect(prompt().value).toBe('');
      await push({ ...call, callId: editCall }, { ...result, callId: editCall }, { ...done, steps: 2 });
      await screen.findByRole('button', { name: 'Accept' });
      expect(uploaded(fetcher, 1)).not.toHaveProperty('value.userMessage');
      expect(uploaded(fetcher, 2)).toHaveProperty('value.userMessage', 'Make it red');
      expect(screen.getByRole('region', { name: 'Draft review' }).textContent).toContain('Make it red');
      expect(prompt().value).toBe('');
    });

    it('gives a message back when the run ends before the agent reads it', async () => {
      const { push } = await live(1);
      await push(call, result);
      type('Make it red');
      await push(done);
      await screen.findByRole('button', { name: 'Accept' });
      expect(prompt().value).toBe('Make it red');
      expect(screen.getByText(/finished before it read your message/)).toBeDefined();
      expect(screen.getByRole('region', { name: 'Draft review' }).textContent).not.toContain('Make it red');
    });

    it('keeps what is drawn when stopped, for the user to accept', async () => {
      const { core, before, push } = await live(1);
      await push(call, result);
      await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
      fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
      fireEvent.click(await screen.findByRole('button', { name: 'Accept' }));
      expect(core.tree()?.children).toHaveLength(1);
      core.undo();
      expect(core.saveJson(editorBlock)).toBe(before);
    });

    it('goes back to the last step that validates when stopped, so Accept works', async () => {
      const { core, push } = await live(2);
      const validate = core.validate.bind(core);
      vi.spyOn(core, 'validate').mockImplementation(() => ({ ...validate(), valid: core.tree()!.children.length < 2 }));
      await push(call, result);
      await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
      await push({ ...call, callId: editCall }, { ...result, callId: editCall });
      await waitFor(() => expect(core.tree()?.children).toHaveLength(2));
      fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
      const accept = await screen.findByRole('button', { name: 'Accept' });
      expect(screen.getByText(/last steps were unfinished/)).toBeDefined();
      fireEvent.click(accept);
      expect(core.tree()?.children).toHaveLength(1);
    });

    it('closes the shortcut sheet on Escape and leaves the draft alone', async () => {
      const { core, push } = await live(1);
      await push(call, result);
      await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
      fireEvent.keyDown(document.body, { key: '?' });
      fireEvent.keyDown(await screen.findByRole('dialog', { name: 'Keyboard shortcuts' }), { key: 'Escape' });
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(core.tree()?.children).toHaveLength(1);
      expect(screen.getByRole('button', { name: 'Stop' })).toBeDefined();
    });

    it('discards a stopped draft on Reject', async () => {
      const { core, before, push } = await live(1);
      await push(call, result);
      await waitFor(() => expect(core.tree()?.children).toHaveLength(1));
      fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
      fireEvent.click(await screen.findByRole('button', { name: 'Reject' }));
      expect(core.saveJson(editorBlock)).toBe(before);
    });

    it('stops a run that waits for an answer', async () => {
      const { core, fetcher } = await send([ask, result, ...edit, { ...done, steps: 2 }], 2);
      await screen.findByRole('group', { name: 'Suggested answers' });
      const document = core.saveJson(editorBlock);
      fireEvent.click(screen.getByRole('button', { name: 'Stop' }));
      expect(screen.getByText('Draft discarded.')).toBeDefined();
      expect(screen.queryByRole('group', { name: 'Suggested answers' })).toBeNull();
      await act(async () => {});
      expect(fetcher).toHaveBeenCalledTimes(3);
      expect(core.saveJson(editorBlock)).toEqual(document);
    });

    it('shows an answer in words as a reply, not a failure, and frees the editor', async () => {
      const { core, fetcher } = await send([{ type: 'delta', runId, channel: 'reasoning', text: 'Hm.' },
        { type: 'delta', runId, channel: 'assistant', text: 'The loop lasts 2 s.' }, { ...done, steps: 0 }], 0);
      expect(await screen.findByText('The loop lasts 2 s.')).toBeDefined();
      expect(screen.getByText('Replied')).toBeDefined();
      expect(screen.queryByRole('alert')).toBeNull();
      expect(prompt().readOnly).toBe(false);
      expect(core.tree()?.children).toHaveLength(1);
      fetcher.mockResolvedValueOnce(new Response(encode(plan, { ...done, steps: 0, reply: 'Yes.' })));
      fireEvent.change(prompt(), { target: { value: 'Does it repeat?' } });
      fireEvent.click(screen.getByRole('button', { name: 'Generate draft' }));
      expect(await screen.findByText('Yes.')).toBeDefined();
      expect(JSON.parse(String(fetcher.mock.calls.at(-1)?.[1]?.body))).toMatchObject({ history: [
        { role: 'user', text: 'Draw a cat' }, { role: 'assistant', text: 'The loop lasts 2 s.' }] });
    });

    const variantSteps = (list: [string, object][]) => list.flatMap(([name, args], index) => {
      const id = `99141f71-0b7e-4c21-8cfd-9f0e8f8ce7${(index + 16).toString(16)}`;
      return [{ ...call, callId: id, name, args }, { ...result, callId: id }];
    });
    const shape = (kind: string): [string, object] => ['create_shape', { parentId: 1, kind, rect: [40, 40, 60, 60] }];
    const text: [string, object] = ['apply_commands', { commands: [{ op: 'addText', parentId: 1, rect: [20, 20, 160, 40], text: 'Hi' }] }];

    it('keeps each variant apart, shows the one picked, and accepts it as one Undo step', async () => {
      const steps = variantSteps([['start_variant', { title: 'Flat' }], shape('rect'), text,
        ['start_variant', { title: 'Round' }], shape('ellipse'), shape('ellipse')]);
      const { core, fetcher } = await send([...steps, { ...done, steps: 6, reply: 'Two looks.' }], 6);
      const variants = await screen.findByRole('group', { name: 'Variants' });
      const [flat, round] = within(variants).getAllByRole('button') as [HTMLElement, HTMLElement];
      expect([flat.textContent, round.textContent]).toEqual(['Flat', 'Round']);
      expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body))).toMatchObject({ askUser: true, variants: true });
      expect(uploaded(fetcher, 6)).toEqual({ kind: 'json', value: { started: 2 } });
      const layers = () => core.tree()!.children.map(({ name }) => name);
      expect(flat.getAttribute('aria-pressed')).toBe('true');
      const first = core.exportBinary();
      expect(layers()).toHaveLength(3); // the box of the first draft, the rectangle, the text
      fireEvent.click(round);
      expect(round.getAttribute('aria-pressed')).toBe('true');
      expect(layers().filter((name) => name.startsWith('Ellipse'))).toHaveLength(2);
      const second = core.exportBinary();
      fireEvent.click(flat);
      expect(core.exportBinary()).toEqual(first);
      fireEvent.click(round);
      expect(core.exportBinary()).toEqual(second);
      fireEvent.click(screen.getByRole('button', { name: 'Accept this variant' }));
      expect(screen.getByText('Variant accepted: Round.')).toBeDefined();
      expect(core.exportBinary()).toEqual(second);
      expect(core.undo()).toBe(true);
      expect(layers()).toEqual(['Rectangle 1']);
    });

    it('lets the agent use a saved motion, the new drawing tools, and draws both again for a picked variant', async () => {
      const linear = { type: 'linear' as const };
      saveMotions([{ id: 'm', name: 'Jump', duration: 0.5, loops: false,
        tracks: [{ key: 'y', mode: 'add', keys: [{ time: 0, value: 0, interpolation: linear }, { time: 0.5, value: -30, interpolation: linear }] }] }]);
      onTestFinished(() => saveMotions([]));
      const { core, fetcher } = await send([...variantSteps([['start_variant', { title: 'Icon' }],
        ['place_icon', { name: 'Heart', at: [200, 200], size: 80 }],
        ['apply_commands', { commands: [{ op: 'addAnimation', duration: 0.2, name: 'hop' }] }],
        ['apply_saved_motion', { name: 'Jump', ids: [2], animationId: 0 }],
        ['apply_saved_motion', { name: 'Jump', ids: [2], animationId: 18 }],
        ['draw_line', { from: [0, 0], to: [90, 0], arrow: 'end' }],
        ['start_variant', { title: 'Round' }], shape('ellipse')]), { ...done, steps: 8 }], 8);
      const variants = await screen.findByRole('group', { name: 'Variants' });
      const [icon, round] = within(variants).getAllByRole('button') as [HTMLElement, HTMLElement];
      expect(JSON.parse(String(fetcher.mock.calls[2]?.[1]?.body))).toMatchObject({ savedMotions: [{ name: 'Jump', duration: 0.5, loops: false }] });
      // No animation has id 0: the agent reads why and can correct itself.
      expect(uploaded(fetcher, 6)).toMatchObject({ value: { error: { message: expect.stringContaining('animationId') } } });
      expect(core.animations()[0]).toMatchObject({ duration: 0.5, properties: [{ objectId: 2, key: 'y' }] });
      const first = core.exportBinary();
      fireEvent.click(round);
      fireEvent.click(icon);
      expect(core.exportBinary()).toEqual(first);
      expect(core.tree()!.children.map(({ name }) => name)).toEqual(['Rectangle 1', 'Heart', 'Arrow']);
    });

    it('offers the finished variant when the run breaks during the next one', async () => {
      const steps = variantSteps([['start_variant', { title: 'Flat' }], shape('rect'), ['start_variant', { title: 'Round' }], shape('ellipse')]);
      const { core } = await send([...steps, { type: 'error', runId, code: 'plannerTimeout' }], 4);
      expect(await screen.findByText('The planner took too long. Try again. One variant is ready to review.')).toBeDefined();
      expect(screen.queryByRole('group', { name: 'Variants' })).toBeNull();
      expect(core.tree()!.children.map(({ name }) => name)).toEqual(['Rectangle 1', 'Rectangle 2']);
      fireEvent.click(screen.getByRole('button', { name: 'Reject' }));
      expect(core.tree()!.children.map(({ name }) => name)).toEqual(['Rectangle 1']);
    });

    it('holds three variants at most, and asks for a drawing before the next start', async () => {
      const steps = variantSteps([shape('rect'), ['start_variant', { title: 'A' }], ['start_variant', { title: 'B' }], shape('rect'),
        ['start_variant', { title: 'C' }], shape('ellipse'), ['start_variant', { title: 'D' }]]);
      const { fetcher } = await send([...steps, { ...done, steps: 7 }], 7);
      const variants = await screen.findByRole('group', { name: 'Variants' });
      expect(within(variants).getAllByRole('button').map((b) => b.textContent)).toEqual(['Variant', 'A', 'C']);
      expect(uploaded(fetcher, 5)).toMatchObject({ value: { error: { code: 'badVariant', message: expect.stringContaining('Draw the variant') } } });
      expect(uploaded(fetcher, 9)).toMatchObject({ value: { error: { message: expect.stringContaining('already 3') } } });
    });

    it('drops a variant that cannot be drawn again and keeps the others', async () => {
      const steps = variantSteps([['start_variant', { title: 'Flat' }], shape('rect'), ['start_variant', { title: 'Round' }], shape('ellipse')]);
      const { core } = await send([...steps, { ...done, steps: 4 }], 4);
      const variants = await screen.findByRole('group', { name: 'Variants' });
      vi.spyOn(core, 'callTool').mockImplementationOnce(() => { throw new Error('unknown object 6'); });
      fireEvent.click(within(variants).getByRole('button', { name: 'Round' }));
      expect(screen.getByText('“Round” could not be drawn again (unknown object 6). Pick another variant.')).toBeDefined();
      expect(core.tree()!.children.map(({ name }) => name)).toEqual(['Rectangle 1', 'Rectangle 2']);
      expect(screen.queryByRole('group', { name: 'Variants' })).toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Accept' }));
      expect(core.canUndo).toBe(true);
    });

    it('offers neither Share nor templates while a draft is open', async () => {
      await send([ask, result, ...edit, { ...done, steps: 2 }], 2);
      await screen.findByRole('group', { name: 'Suggested answers' });
      fireEvent.click(screen.getByRole('menuitem', { name: 'File' }));
      expect(screen.queryByRole('menuitem', { name: /^Share/ })).toBeNull();
      expect(screen.queryByRole('menuitem', { name: /^New from template/ })).toBeNull();
    });
  });
});
