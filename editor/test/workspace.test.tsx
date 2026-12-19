// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Workspace } from '../src/app/Workspace';
import { EditorCore } from '../src/core/editor-core';
import { chooseMenu } from './menu';

const wasm = readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm'));
const tabNames = () => within(screen.getByRole('tablist', { name: 'Projects' })).getAllByRole('tab').map((tab) => tab.textContent);

describe('Workspace', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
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
});
