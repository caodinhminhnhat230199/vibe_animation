// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { findIcons, ICONS } from '../src/panels/icon-library';
import { IconDialog } from '../src/panels/IconDialog';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

let core: EditorCore;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(`${__dirname}/../src/wasm/vbie_editor_wasm_bg.wasm`));
});
afterEach(() => {
  cleanup();
  core.free();
});

it('imports_every_icon_whole_and_inside_its_box', () => {
  expect(new Set(ICONS.map((i) => i.name)).size).toBe(ICONS.length);
  for (const icon of ICONS) {
    const made = core.callTool('place_icon', { name: icon.name, at: [120, 120], size: 240, color: '#112233' });
    const { id } = (made as { value: { id: number } }).value;
    const [x, y, w, h] = core.bounds([id])!.aabb;
    expect(Math.min(x, y), icon.name).toBeGreaterThanOrEqual(-0.01);
    expect(Math.max(x + w, y + h), icon.name).toBeLessThanOrEqual(240.01);
    expect(Math.max(w, h), icon.name).toBeGreaterThan(115);
    core.undo();
  }
});

it('finds_icons_by_other_words_and_places_one_in_the_middle', () => {
  expect(findIcons('love').map((i) => i.name)).toEqual(['Heart']);
  const ui = createStore<UiState>({ ...initialUi });
  const onClose = vi.fn();
  render(<IconDialog core={core} ui={ui} edit={makeEdit(ui, () => undefined)} onClose={onClose} />);
  fireEvent.change(screen.getByLabelText('Search icons'), { target: { value: 'nothing like it' } });
  expect(screen.getByText(/No icon matches/)).toBeTruthy();
  fireEvent.change(screen.getByLabelText('Search icons'), { target: { value: 'star' } });
  fireEvent.click(screen.getByLabelText('Star'));
  expect(onClose).toHaveBeenCalledOnce();
  const { width, height } = core.artboard()!;
  const [x, y, w, h] = core.bounds(ui.get().selection)!.aabb;
  expect(Math.abs(x + w / 2 - width / 2)).toBeLessThan(width / 50);
  expect(Math.abs(y + h / 2 - height / 2)).toBeLessThan(height / 50);
});
