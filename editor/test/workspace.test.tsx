// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { restoreProjects, Workspace } from '../src/app/Workspace';
import { parseSession, type Session } from '../src/io/session';
import { EditorCore } from '../src/core/editor-core';
import { chooseMenu } from './menu';

const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const tabNames = () => within(screen.getByRole('tablist', { name: 'Projects' })).getAllByRole('tab').map((tab) => tab.textContent);

describe('Workspace', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('opens projects in tabs, keeps each document and its unsaved state, and confirms closing unsaved work', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const first = await EditorCore.create(wasm);
    render(<Workspace first={first} />);
    expect(tabNames()).toEqual(['Untitled']);

    const board = first.tree()!.id;
    act(() => { first.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Kept' } } }]); });
    expect(tabNames()).toEqual(['Untitled•']);

    chooseMenu('File', 'New project');
    await waitFor(() => expect(tabNames()).toEqual(['Untitled•', 'Untitled 2']));
    expect(screen.getByRole('tab', { name: 'Untitled 2' }).getAttribute('aria-selected')).toBe('true');
    expect(screen.queryByText('Kept')).toBeNull();

    fireEvent.click(screen.getByRole('tab', { name: /^Untitled•/ }));
    expect(screen.getByText('Kept')).toBeDefined();
    expect(first.tree()!.children.map((child) => child.name)).toEqual(['Kept']);

    const confirm = vi.fn(() => false);
    vi.stubGlobal('confirm', confirm);
    fireEvent.click(screen.getByRole('button', { name: 'Close Untitled' }));
    expect(confirm).toHaveBeenCalledWith('Close Untitled without saving?');
    expect(tabNames()).toEqual(['Untitled•', 'Untitled 2']);

    confirm.mockReturnValue(true);
    fireEvent.click(screen.getByRole('button', { name: 'Close Untitled' }));
    expect(tabNames()).toEqual(['Untitled 2']);
    expect(screen.getByRole('tab', { name: 'Untitled 2' }).getAttribute('aria-selected')).toBe('true');

    // Closing the last project leaves a fresh one.
    fireEvent.click(screen.getByRole('button', { name: 'Close Untitled 2' }));
    await waitFor(() => expect(tabNames()).toEqual(['Untitled']));
    expect(confirm).toHaveBeenCalledTimes(2);
  });

  it('snapshots the open tabs and restores their documents, names, unsaved state and active tab', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    let stored: Session | null = null;
    const session = { load: async () => stored, save: vi.fn(async (next: Session) => { stored = next; }) };
    const first = await EditorCore.create(wasm);
    const view = render(<Workspace first={first} session={session} />);
    const board = first.tree()!.id;
    act(() => { first.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Kept' } } }]); });
    chooseMenu('File', 'New project');
    await waitFor(() => expect(tabNames()).toEqual(['Untitled•', 'Untitled 2']));

    act(() => { window.dispatchEvent(new Event('pagehide')); });
    await waitFor(() => expect(stored?.projects.map((p) => [p.fileName, p.dirty])).toEqual([['Untitled', true], ['Untitled 2', false]]));
    expect(stored!.active).toBe(1);
    view.unmount();

    const reopened = await EditorCore.create(wasm);
    const initial = await restoreProjects(reopened, await session.load());
    render(<Workspace first={reopened} initial={initial} session={session} />);
    expect(tabNames()).toEqual(['Untitled•', 'Untitled 2']);
    expect(screen.getByRole('tab', { name: 'Untitled 2' }).getAttribute('aria-selected')).toBe('true');
    fireEvent.click(screen.getByRole('tab', { name: /^Untitled•/ }));
    expect(screen.getByText('Kept')).toBeDefined();
    expect(reopened.tree()!.children.map((child) => child.name)).toEqual(['Kept']);
  });

  it('shows_a_hidden_layer_at_its_old_opacity_after_a_reload', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    let stored: Session | null = null;
    const session = { load: async () => stored, save: async (next: Session) => { stored = next; } };
    const first = await EditorCore.create(wasm);
    const view = render(<Workspace first={first} session={session} />);
    let id = 0;
    act(() => { [id] = first.apply([{ op: 'create', object: { type: 'Group', parentId: first.tree()!.id, props: { opacity: 0.5 } } }]) as [number]; });
    fireEvent.click(screen.getByRole('button', { name: 'Hide layer' }));
    expect(first.props([id]).opacity!.value).toBe(0);
    act(() => { window.dispatchEvent(new Event('pagehide')); });
    await waitFor(() => expect(stored).not.toBeNull());
    view.unmount();

    const reopened = await EditorCore.create(wasm);
    render(<Workspace first={reopened} initial={await restoreProjects(reopened, stored)} />);
    fireEvent.click(screen.getByRole('button', { name: 'Show layer' }));
    expect(reopened.props([id]).opacity!.value).toBe(0.5);
  });

  it('keeps_locks_and_hidden_opacity_on_another_artboard_across_a_reload', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    let stored: Session | null = null;
    const session = { load: async () => stored, save: async (next: Session) => { stored = next; } };
    const first = await EditorCore.create(wasm);
    const view = render(<Workspace first={first} session={session} />);
    let board = 0;
    let id = 0;
    let gone = 0;
    act(() => {
      [board] = first.apply([{ op: 'addArtboard', width: 100, height: 100 }]) as [number];
      first.setActiveArtboard(board);
      [id] = first.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { opacity: 0.5 } } }]) as [number];
    });
    fireEvent.click(screen.getByRole('button', { name: 'Hide layer' }));
    fireEvent.click(screen.getByRole('button', { name: 'Lock layer' }));
    // A deleted layer's lock must not come back: the next new layer takes its id.
    act(() => { [gone] = first.apply([{ op: 'create', object: { type: 'Group', parentId: board } }]) as [number]; });
    fireEvent.click(screen.getByRole('button', { name: 'Lock layer' }));
    act(() => { first.apply([{ op: 'delete', id: gone }]); });
    act(() => { window.dispatchEvent(new Event('pagehide')); });
    await waitFor(() => expect(stored).not.toBeNull());
    view.unmount();

    const reopened = await EditorCore.create(wasm);
    const initial = await restoreProjects(reopened, stored);
    expect(initial!.projects[0]!.ui.get().locked).toEqual([id]);
    render(<Workspace first={reopened} initial={initial} />);
    act(() => reopened.setActiveArtboard(board));
    expect(screen.getByRole('button', { name: 'Unlock layer' })).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Show layer' }));
    expect(reopened.props([id]).opacity!.value).toBe(0.5);
  });

  it('deletes the open artboard, shows the first one and brings it back on undo', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    const core = await EditorCore.create(wasm);
    render(<Workspace first={core} />);
    const first = core.tree()!.id;
    let board = 0;
    act(() => {
      [board] = core.apply([{ op: 'addArtboard', name: 'Two', width: 100, height: 100 }]) as [number];
      core.setActiveArtboard(board);
      core.apply([{ op: 'create', object: { type: 'Group', parentId: board } }]);
    });
    const picker = () => screen.getByRole<HTMLSelectElement>('combobox', { name: 'Active artboard' });
    expect(picker().value).toBe(String(board));
    fireEvent.click(screen.getByRole('button', { name: 'Lock layer' }));
    fireEvent.click(screen.getByRole('button', { name: 'Delete artboard' }));
    expect(core.artboards().map((a) => a.id)).toEqual([first]);
    expect(picker().value).toBe(String(first));
    expect(core.tree()!.children).toEqual([]);
    act(() => { core.undo(); });
    expect(picker().value).toBe(String(board));
    expect(core.tree()!.children).toHaveLength(1);
    // The lock went with the artboard: a new layer that takes the id is not locked.
    expect(screen.getByRole('button', { name: 'Lock layer' })).toBeDefined();
  });

  it('ignores a malformed or empty session and drops projects that no longer open', async () => {
    expect(parseSession(null)).toBeNull();
    expect(parseSession({ active: 0, projects: [] })).toBeNull();
    expect(parseSession({ active: 'x', projects: [{ fileName: 'a', json: '{}', dirty: false }] })).toBeNull();
    expect(parseSession({ active: 9, projects: [{ fileName: 'a', json: '{}', dirty: false }, { fileName: 1 }] }))
      .toEqual({ active: 0, projects: [{ fileName: 'a', json: '{}', dirty: false }] });

    const first = await EditorCore.create(wasm);
    expect(await restoreProjects(first, { active: 0, projects: [{ fileName: 'Broken', json: 'not json', dirty: false }] })).toBeNull();
    expect(first.tree()!.children).toEqual([]);
  });

  it('opens a template in place of an untouched blank tab, and beside a tab with work in it', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    render(<Workspace first={await EditorCore.create(wasm)} />);
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null); // the cards draw in e2e, not here
    fireEvent.click(screen.getByRole('button', { name: 'Start from a template' }));
    fireEvent.click(screen.getByRole('button', { name: /^Spinner/ }));
    await waitFor(() => expect(tabNames()).toEqual(['Spinner']));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Start from a template' })).toBeNull();
    expect(screen.getByText('Arc')).toBeDefined();

    chooseMenu('File', 'New from template');
    fireEvent.click(screen.getByRole('button', { name: /^Cat/ }));
    await waitFor(() => expect(tabNames()).toEqual(['Spinner', 'Cat']));
  });

  it('opens one tab for a double click, and none once the picker is closed', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    render(<Workspace first={await EditorCore.create(wasm)} />);
    chooseMenu('File', 'New from template');
    fireEvent.click(screen.getByRole('button', { name: /^Cat/ }));
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    await act(() => new Promise((r) => setTimeout(r, 200)));
    expect(tabNames()).toEqual(['Untitled']);

    chooseMenu('File', 'New from template');
    fireEvent.click(screen.getByRole('button', { name: /^Cat/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Cat/ }));
    await waitFor(() => expect(tabNames()).toEqual(['Cat']));
    await act(() => new Promise((r) => setTimeout(r, 200)));
    expect(tabNames()).toEqual(['Cat']);
  });

  it('keeps a tab whose second artboard has content', async () => {
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
    vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    const source = await EditorCore.create(wasm);
    source.apply([{ op: 'addArtboard', name: 'Two', width: 100, height: 100 }]);
    const first = await EditorCore.create(wasm);
    first.open(source.exportBinary());
    source.free();
    render(<Workspace first={first} />);
    chooseMenu('File', 'New from template');
    fireEvent.click(screen.getByRole('button', { name: /^Spinner/ }));
    await waitFor(() => expect(tabNames()).toEqual(['Untitled', 'Spinner']));
  });
});
