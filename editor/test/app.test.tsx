// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { decode } from '@vbie/web/render';
import { App } from '../src/app/App';
import { stepPreview } from '../src/app/preview';
import { EditorCore } from '../src/core/editor-core';
import { LiveEdit } from '../src/core/live';
import { EditorError, treeIds, type TreeNode } from '../src/core/types';
import { FileTooLarge } from '../src/io/files';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { chooseMenu } from './menu';

// jsdom's URL rejects file: paths for fs, so paths are joined instead.
const bounce = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/bounce.vbie.json')));
const button = new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/button.vbie.json')));
// `picked.next`: what the next openFile returns (or throws); bounce by default.
const picked = vi.hoisted(() => ({ next: null as null | (() => unknown) }));
vi.mock('../src/io/files', async (load) => ({
  ...(await load<typeof import('../src/io/files')>()),
  openFile: async () => (picked.next ? picked.next() : { name: 'bounce.vbie.json', bytes: bounce, handle: undefined }),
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
    chooseMenu('File', 'Open…');
    await waitFor(() => expect(tag).toHaveBeenCalledTimes(2));
    const [[first], [second]] = tag.mock.calls;
    expect(second).not.toBe(first);
    expect(core.copy([2]).source).toBe(second);
  });

  it('the_palette_offers_undo_right_after_a_drag_commits', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    HTMLElement.prototype.scrollIntoView ??= () => {}; // not in jsdom
    const c = core = await EditorCore.create(readFileSync(wasmUrl));
    render(<App core={c} ui={createStore(initialUi)} />);
    act(() => {
      c.begin();
      c.apply([{ op: 'create', object: { type: 'Group', parentId: c.tree()!.id } }]);
    });
    act(() => c.commit()); // the undo step appears here, without a new revision
    fireEvent.keyDown(window, { key: 'k', code: 'KeyK', metaKey: true });
    expect(screen.getByRole('option', { name: /Undo/ }).getAttribute('aria-disabled')).toBe('false');
  });

  it('dirty_indicator_guards_open_and_blocks_reentrant_open_clicks', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(readFileSync(wasmUrl));
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);

    // Mutate doc -> dirty indicator appears.
    act(() => {
      const board = core!.artboard()!;
      core!.apply([{ op: 'addShape', parentId: board.id, kind: 'rect', rect: [10, 10, 50, 50] }]);
    });
    expect(screen.getByText('Untitled •')).toBeTruthy();

    // User cancels confirm -> open is aborted without opening file.
    const confirmSpy = vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValue(true);
    const openSpy = vi.spyOn(core, 'open');
    chooseMenu('File', 'Open…');
    expect(confirmSpy).toHaveBeenCalledOnce();
    expect(openSpy).not.toHaveBeenCalled();

    // Re-entrancy: two rapid Open clicks while picker is pending only invoke openFile once.
    let resolvePicker!: (v: unknown) => void;
    let pickerCalls = 0;
    picked.next = () => {
      pickerCalls += 1;
      return new Promise((r) => { resolvePicker = r; });
    };
    chooseMenu('File', 'Open…');
    chooseMenu('File', 'Open…');
    expect(pickerCalls).toBe(1);
    resolvePicker({ name: 'bounce.vbie.json', bytes: bounce, handle: undefined });
    await waitFor(() => expect(openSpy).toHaveBeenCalledOnce());
    expect(screen.getByText('bounce')).toBeTruthy();
    picked.next = null;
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
    vi.restoreAllMocks();
    picked.next = null;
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
    const [pasted, ...rest] = ui.get().selection;
    expect([pasted !== 2, rest]).toEqual([true, []]); // the created root, selected
    expect(core.bounds([pasted])).toEqual(core.bounds([2])); // in place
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
    const dialog = document.body.appendChild(document.createElement('div'));
    dialog.setAttribute('aria-modal', 'true');
    expect([clip('paste', copied.text).prevented, clip('copy').prevented]).toEqual([false, false]); // a dialog is open
    dialog.remove();

    const rev = core.revision;
    expect(() => clip('paste', '{"vbie":"nodes","version":1,"objects":[{"type":"Bogus"}]}')).not.toThrow();
    expect(ui.get().status).toMatch(/Bogus/);
    expect(core.revision).toBe(rev);
  });

  it('imports_svg_files_from_the_picker_and_drops_with_a_size_limit', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D); // Viewport listeners on
    core = await EditorCore.create(readFileSync(wasmUrl));
    const ui = createStore(initialUi);
    const view = render(<App core={core} ui={ui} />);
    const names = () => core!.tree()!.children.map((n: TreeNode) => n.name);

    picked.next = () => ({ name: 'logo.svg', bytes: new TextEncoder().encode('<svg xmlns="http://www.w3.org/2000/svg"><rect width="5" height="5"/></svg>') });
    chooseMenu('Insert', 'Import SVG…');
    await waitFor(() => expect(names()).toContain('logo'));
    expect(ui.get().selection).toEqual([core.tree()!.children.at(-1)!.id]);
    expect(ui.get().toast).toBe('Imported 1 path');

    picked.next = () => { throw new FileTooLarge('big.svg'); };
    chooseMenu('Insert', 'Import SVG…');
    await waitFor(() => expect(ui.get().toast).toBe('the file is over 16 MiB'));

    const rev = core.revision;
    const big = { name: 'big.svg', type: '', size: 16 * 1024 * 1024 + 1, text: vi.fn() };
    const e = new MouseEvent('drop', { bubbles: true, cancelable: true });
    Object.defineProperty(e, 'dataTransfer', { value: { types: ['Files'], files: [big] } });
    ui.set({ toast: '' });
    view.container.querySelector('canvas')!.dispatchEvent(e);
    expect(ui.get().toast).toBe('the file is over 16 MiB');
    expect(big.text).not.toHaveBeenCalled();
    expect(core.revision).toBe(rev);
  });

  it('places_pictures_from_the_picker_a_drop_and_a_paste', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.stubGlobal('createImageBitmap', async () => ({ width: 1, height: 1, close() {} })); // not in jsdom
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    const c = core = await EditorCore.create(readFileSync(wasmUrl));
    const ui = createStore(initialUi);
    const view = render(<App core={c} ui={ui} />);
    const names = () => c.tree()!.children.map((n: TreeNode) => `${n.type} ${n.name}`);
    const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='), (x) => x.charCodeAt(0));

    picked.next = () => ({ name: 'logo.png', bytes: png });
    chooseMenu('Insert', 'Import image…');
    await waitFor(() => expect(names()).toEqual(['Image logo']));
    expect(ui.get().selection).toEqual([c.tree()!.children[0].id]);

    const file = Object.assign(new File([png], 'photo.png', { type: 'image/png' }), { arrayBuffer: async () => png.buffer });
    const drop = new MouseEvent('drop', { bubbles: true, cancelable: true, clientX: 30, clientY: 40 });
    Object.defineProperty(drop, 'dataTransfer', { value: { types: ['Files'], files: [file] } });
    view.container.querySelector('canvas')!.dispatchEvent(drop);
    await waitFor(() => expect(names()).toEqual(['Image logo', 'Image photo']));
    expect([c.props(ui.get().selection).x.value, c.props(ui.get().selection).y.value]).toEqual([30, 40]);

    const paste = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(paste, 'clipboardData', { value: { getData: () => '', files: [file] } });
    window.dispatchEvent(paste);
    expect(paste.defaultPrevented).toBe(true);
    await waitFor(() => expect(names()).toHaveLength(3));
    c.undo(); // one step each
    expect(names()).toHaveLength(2);

    // A picture that is ready in the middle of a drag waits for its end: the drag stays one layer.
    const canvas = view.container.querySelector('canvas')!;
    canvas.setPointerCapture = vi.fn();
    const pointer = (type: string, at: number, buttons: number) => {
      const e = new MouseEvent(type, { bubbles: true, button: 0, buttons, clientX: at, clientY: at });
      Object.defineProperties(e, { isPrimary: { value: true }, pointerId: { value: 1 } });
      act(() => void canvas.dispatchEvent(e));
    };
    const again = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(again, 'clipboardData', { value: { getData: () => '', files: [file] } });
    act(() => ui.set({ tool: 'rect', selection: [] }));
    window.dispatchEvent(again);
    pointer('pointerdown', 10, 1);
    pointer('pointermove', 40, 1);
    await new Promise((done) => setTimeout(done, 120));
    expect(names()).toHaveLength(3);
    pointer('pointermove', 60, 1);
    pointer('pointerup', 60, 0);
    await waitFor(() => expect(names()).toEqual(['Image logo', 'Image photo', 'Shape Rectangle 1', 'Image photo']));
  });
});

describe.skipIf(!built && !process.env.CI)('App modes', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    core?.free();
    core = undefined;
  });

  async function mount() {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D); // Viewport keys on
    core = await EditorCore.create(readFileSync(wasmUrl));
    const ui = createStore(initialUi);
    const view = render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    return { core, ui, cell: view.container.querySelector('.canvas') as HTMLElement };
  }

  it('entering_animate_creates_the_first_animation', async () => {
    const { core, ui, cell } = await mount();
    const anims = core.animations();
    expect(anims.map((a) => a.name)).toEqual(['Animation 1']);
    expect(ui.get()).toMatchObject({ mode: 'animate', animation: anims[0].id });
    expect(cell.classList.contains('animate')).toBe(true);
    expect(core.pose).toEqual({ animation: anims[0].id, time: 0 });

    fireEvent.keyDown(window, { key: '.', code: 'Period' });
    expect(ui.get().time).toBeCloseTo(1 / 60, 9);
    expect(core.pose?.time).toBe(ui.get().time);
    fireEvent.keyDown(window, { key: ',', code: 'Comma' });
    expect(ui.get().time).toBe(0);
    fireEvent.keyDown(window, { key: 'Enter', code: 'Enter' });
    expect(ui.get().playing).toBe(true);
    fireEvent.keyDown(window, { key: 'k', code: 'KeyK' });
    expect(ui.get().playing).toBe(false);

    fireEvent.click(screen.getByRole('button', { name: 'Design' }));
    expect(cell.classList.contains('animate')).toBe(false);
    expect(core.pose).toBeNull();
    fireEvent.keyDown(window, { key: 'Enter', code: 'Enter' }); // no play in Design mode
    expect(ui.get().playing).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(core.animations()).toHaveLength(1); // the existing one is reused
  });

  it('a_pointerdown_anywhere_pauses_first', async () => {
    const { ui } = await mount();
    ui.set({ time: 0.4873, playing: true });
    const field = document.body.appendChild(document.createElement('input'));
    const seen: [boolean, number][] = [];
    field.addEventListener('pointerdown', () => seen.push([ui.get().playing, ui.get().time])); // a scrub latches here
    try {
      fireEvent.pointerDown(field);
      expect(seen).toEqual([[false, 29 / 60]]);
    } finally {
      field.remove();
    }
  });

  it('the_play_button_toggles_after_the_capture_pause', async () => {
    const { ui } = await mount();
    const press = (name: string) => {
      const b = screen.getByRole('button', { name });
      fireEvent.pointerDown(b);
      fireEvent.click(b);
    };
    press('Play');
    expect(ui.get().playing).toBe(true);
    ui.set({ time: 0.4873 });
    press('Pause'); // the window capture pause must not run first, or the click would play again
    expect(ui.get()).toMatchObject({ playing: false, time: 29 / 60 });
  });

  it('deleting_the_last_animation_returns_to_design', async () => {
    const { core, ui } = await mount();
    fireEvent.click(screen.getByRole('button', { name: 'Delete animation Animation 1' }));
    expect(core.animations()).toEqual([]);
    expect(ui.get()).toMatchObject({ mode: 'design', animation: null });
    expect(screen.queryByLabelText('Timeline')).toBeNull();
  });

  it('a_rejected_first_animation_stays_in_design', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    core = await EditorCore.create(readFileSync(wasmUrl));
    vi.spyOn(core, 'apply').mockImplementation(() => { throw new EditorError('badCommand', 'no'); });
    const ui = createStore(initialUi);
    render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(ui.get()).toMatchObject({ mode: 'design', status: 'no' });
  });

  it('undo_of_the_first_animation_leaves_a_clean_pose', async () => {
    const { core, ui } = await mount();
    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    expect(core.animations()).toEqual([]);
    expect(ui.get()).toMatchObject({ mode: 'design', animation: null, time: 0 }); // no animation left: Design (ruling)
    expect(core.pose).toBeNull();
    fireEvent.keyDown(window, { key: 'Z', code: 'KeyZ', metaKey: true, shiftKey: true }); // redo brings it back
    expect(ui.get().animation).toBe(core.animations()[0].id);
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(core.pose).toEqual({ animation: core.animations()[0].id, time: 0 });
    expect(core.animations()).toHaveLength(1);
  });

  it('open_drops_key_and_animation_ids_of_the_old_document', async () => {
    const { core, ui } = await mount();
    core.open(bounce);
    ui.set({ animation: 6, keys: [9, 12] });
    chooseMenu('File', 'Open…'); // bounce again: the same ids name new objects
    await waitFor(() => expect(ui.get().fileName).toBe('bounce.vbie.json'));
    expect(ui.get()).toMatchObject({ mode: 'animate', animation: 6, keys: [] });
  });

  it('undo_commits_an_open_live_edit_first', async () => {
    const { core, ui } = await mount();
    fireEvent.click(screen.getByRole('button', { name: 'Design' }));
    core.open(bounce);
    const name = () => core.tree()?.children.find((n) => n.id === 2)?.name;
    const live = new LiveEdit(core);
    live.change(() => [{ op: 'set', id: 2, key: 'name', value: 'Moved' }], 'preview'); // a scrub in progress
    expect(() => fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true })).not.toThrow();
    expect(live.open).toBe(false);
    expect(name()).toBe('Box');
    expect(ui.get().status).toBe('');
  });
});

describe.skipIf(!built && !process.env.CI)('App state machine inspector', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    core?.free();
    core = undefined;
  });

  async function mountButton() {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    core = await EditorCore.create(readFileSync(wasmUrl));
    core.open(button);
    const ui = createStore(initialUi);
    const view = render(<App core={core} ui={ui} />);
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    fireEvent.click(screen.getByRole('tab', { name: 'State Machine' }));
    return { core, ui, view };
  }

  it('right_panel_switches_to_state_machine_context', async () => {
    const { ui, view } = await mountButton();
    const design = view.container.querySelector('.design') as HTMLElement;
    const canvas = view.container.querySelector('.canvas') as HTMLElement;

    fireEvent.click(screen.getByRole('button', { name: 'State Idle' }));
    expect(within(design).getByLabelText('Animation')).toBeTruthy();

    fireEvent.pointerDown(canvas);
    expect(ui.get().graphSel).toBeNull();
    expect(within(design).queryByLabelText('Animation')).toBeNull();
  });

  it('deleting_an_animation_prunes_the_graph', async () => {
    const { core, ui } = await mountButton();
    fireEvent.click(screen.getByRole('button', { name: 'State Idle' }));
    expect(ui.get().graphSel).toEqual({ kind: 'state', id: 65 });

    fireEvent.click(screen.getByRole('tab', { name: 'Timeline' }));
    fireEvent.click(screen.getByRole('button', { name: 'Delete animation Idle' }));

    expect(ui.get().graphSel).toBeNull();
    expect(core.stateMachines()[0].layers[0].states.some((s) => s.id === 65)).toBe(false);

    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    const layer = core.stateMachines()[0].layers[0];
    expect(layer.states.some((s) => s.id === 65)).toBe(true);
    const trIds = new Set(layer.transitions.map((t) => t.id));
    for (const id of [70, 71, 73, 80, 84]) expect(trIds.has(id)).toBe(true);
  });

  it('preview_blocks_edits_and_restores', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    core = await EditorCore.create(readFileSync(wasmUrl));
    core.open(button);
    const ui = createStore<UiState>({ ...initialUi, tool: 'rect', selection: [2] });
    const view = render(<App core={core} ui={ui} />);

    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(ui.get().preview).toBe(true);
    expect(core.playing).toBe(true);
    expect(screen.getByRole('tab', { name: 'State Machine' }).getAttribute('aria-selected')).toBe('true');
    expect(screen.getByLabelText('Live hover')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Fire success' })).toBeTruthy();
    expect(view.container.querySelector('.layers')!.hasAttribute('inert')).toBe(true);

    const beforeJson = JSON.stringify(core.stateMachines());
    const beforeUndo = core.canUndo;
    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    fireEvent.keyDown(window, { key: 'Backspace', code: 'Backspace' });
    const nameInput = screen.getByLabelText('Name') as HTMLInputElement;
    nameInput.focus();
    fireEvent.change(nameInput, { target: { value: 'Hacked' } });
    fireEvent.blur(nameInput);

    expect(JSON.stringify(core.stateMachines())).toBe(beforeJson);
    expect(core.canUndo).toBe(beforeUndo);
    expect(ui.get().status).toBe('Leave Preview to edit');

    fireEvent.click(screen.getByRole('button', { name: 'Fire success' }));
    act(() => {
      stepPreview(core!, ui, 0.2);
      stepPreview(core!, ui, 0.25);
    });
    expect(view.container.querySelector('.sm-log')!.textContent).toContain('success done');

    const hoverLive = screen.getByLabelText('Live hover') as HTMLInputElement;
    fireEvent.click(hoverLive);
    expect(document.activeElement).not.toBe(hoverLive);

    fireEvent.keyDown(window, { key: 'Escape', code: 'Escape' });
    expect(ui.get().preview).toBe(false);
    expect(core.playing).toBe(false);
    expect(ui.get().tool).toBe('rect');
    expect(ui.get().selection).toEqual([2]);
    expect(ui.get().mode).toBe('design');
    expect(ui.get().tab).toBe('timeline');

    // Dropping the session via core.open() from Animate mode exits Preview cleanly and prunes animations/pose.
    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(ui.get().preview).toBe(true);
    core.open(bounce);
    expect(ui.get().preview).toBe(false);
    expect(ui.get().status).toBe('Preview stopped');
    expect(ui.get().animation).toBe(core.animations()[0].id);
    expect(core.pose).toEqual({ animation: core.animations()[0].id, time: 0 });
  });

  it('preview_leaves_through_the_mode_switch_and_hides_the_locked_agent_tab', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    core = await EditorCore.create(readFileSync(wasmUrl));
    core.open(button);
    const ui = createStore<UiState>({ ...initialUi });
    render(<App core={core} ui={ui} />);

    fireEvent.click(screen.getByRole('tab', { name: 'AI Agent' }));
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(ui.get().preview).toBe(true);
    expect(screen.getByRole('tab', { name: 'Design' }).getAttribute('aria-selected')).toBe('true');
    const design = screen.getByRole('button', { name: 'Design' });
    expect(design.closest('[inert]')).toBeNull();
    expect(design.getAttribute('aria-pressed')).toBe('false');

    fireEvent.click(screen.getByRole('button', { name: 'Animate' }));
    expect(ui.get().preview).toBe(false);
    expect(core.playing).toBe(false);
    expect(ui.get().mode).toBe('animate');
    expect(screen.getByRole('tab', { name: 'AI Agent' }).getAttribute('aria-selected')).toBe('true');
  });

  it('toggles_shape_mask_in_layers_undoes_cleanly_and_blocks_in_preview', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({} as CanvasRenderingContext2D);
    core = await EditorCore.create(readFileSync(wasmUrl));
    // Two sibling Shapes under Artboard: id 2 (first) + id 5 (second).
    core.apply([
      { op: 'addShape', parentId: 1, kind: 'rect', rect: [0, 0, 50, 50] },
      { op: 'addShape', parentId: 1, kind: 'rect', rect: [0, 0, 80, 80] },
    ]);
    const tree0 = core.tree()!;
    const shape1Id = tree0.children[0].id;
    const ui = createStore<UiState>({ ...initialUi, selection: [shape1Id] });
    const view = render(<App core={core} ui={ui} />);

    // Right-click first Shape -> "Use as mask"
    const row = screen.getByText(tree0.children[0].name).closest('[role="treeitem"]')!;
    fireEvent.contextMenu(row, { clientX: 20, clientY: 20 });
    fireEvent.click(screen.getByRole('menuitem', { name: 'Use as mask' }));
    expect(core.tree()!.children[0].mask).toBe('alpha');
    expect(decode(core.drawList()).some((c) => c.op === 'maskBegin')).toBe(true);
    const block = { version: 1 as const, selection: [] as number[], view: { x: 0, y: 0, zoom: 1 } };
    expect(JSON.parse(core.saveJson(block)).minRuntime).toEqual({ major: 1, minor: 1 });

    // Undo restores unmasked state and minRuntime 1.0
    fireEvent.keyDown(window, { key: 'z', code: 'KeyZ', metaKey: true });
    expect(core.tree()!.children[0].mask).toBeUndefined();
    expect(decode(core.drawList()).some((c) => c.op === 'maskBegin')).toBe(false);
    expect(JSON.parse(core.saveJson(block)).minRuntime).toEqual({ major: 1, minor: 0 });

    // Re-enable mask + Preview mode: layers panel is inert and menu cannot edit
    fireEvent.contextMenu(screen.getByText(tree0.children[0].name).closest('[role="treeitem"]')!);
    fireEvent.click(screen.getByRole('menuitem', { name: 'Use as mask' }));
    act(() => core!.open(button));
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    expect(view.container.querySelector('.layers')!.hasAttribute('inert')).toBe(true);
  });
});
