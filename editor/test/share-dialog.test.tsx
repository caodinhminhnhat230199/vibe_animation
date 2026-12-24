// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { ClipPlayer } from '../src/export/clip';
import { ShareDialog } from '../src/panels/ShareDialog';

let core: EditorCore;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
});
afterEach(() => {
  cleanup();
  core.free();
});

const open = (onClose = () => {}) => render(<ShareDialog core={core} fileName="Cat.vbie" animation={null} onClose={onClose} />);

it('keeps every key from the editor behind it, closes on Escape and gives focus back', () => {
  const opener = document.body.appendChild(document.createElement('button'));
  opener.focus();
  const behind = vi.fn();
  window.addEventListener('keydown', behind);
  const onClose = vi.fn();
  const { unmount } = open(onClose);
  fireEvent.keyDown(document.activeElement!, { key: 'Backspace' });
  fireEvent.keyDown(document.body, { key: 'z', metaKey: true });
  expect(onClose).not.toHaveBeenCalled();
  fireEvent.keyDown(document.body, { key: 'Escape' });
  expect(onClose).toHaveBeenCalledOnce();
  expect(behind).not.toHaveBeenCalled();
  unmount();
  expect(document.activeElement).toBe(opener);
  window.removeEventListener('keydown', behind);
  opener.remove();
});

it('refuses a link to an artboard whose name another one has first', async () => {
  core.apply([{ op: 'addArtboard', name: core.artboards()[0]!.name, width: 100, height: 100 }]);
  core.setActiveArtboard(core.artboards()[1]!.id);
  open();
  fireEvent.click(screen.getByRole('radio', { name: 'Link' }));
  fireEvent.click(screen.getByRole('button', { name: /link/i }));
  await waitFor(() => expect(screen.getByText('Give this artboard a name that no other one has, then share it again.')).toBeDefined());
});

it('opens an artboard without animations as a still picture', async () => {
  expect(core.animations()).toEqual([]);
  const clip = await ClipPlayer.open(core.exportBinary(), 0);
  clip.advance(1);
  expect(clip.width).toBe(core.artboard()!.width);
  clip.close();
});
