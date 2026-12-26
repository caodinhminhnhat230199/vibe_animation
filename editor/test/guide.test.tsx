// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { shortcut, type Action } from '../src/app/shortcuts';
import { GuideCard } from '../src/panels/GuideCard';
import { SHORTCUTS, ShortcutsDialog } from '../src/panels/ShortcutsDialog';

beforeEach(() => localStorage.clear());
afterEach(cleanup);

/** The key press a sheet entry such as “⇧⌘Z” stands for. */
const press = (keys: string) => {
  const key = keys.replace(/[⇧⌘⌥]/g, '');
  const code = /^\d$/.test(key) ? `Digit${key}` : { ',': 'Comma', '.': 'Period', ']': 'BracketRight', '[': 'BracketLeft' }[key] ?? (/^[A-Z]$/.test(key) ? `Key${key}` : key);
  const named = { '⌫': 'Backspace', '↵': 'Enter' }[key] ?? key;
  return { key: named, code, shift: keys.includes('⇧'), alt: keys.includes('⌥'), mod: keys.includes('⌘') };
};

it('lists every shortcut with the keys that run it', () => {
  const rows = SHORTCUTS.flatMap((g) => g.rows).filter((r) => r.action);
  for (const r of rows) for (const keys of r.keys) expect(shortcut(press(keys)), `${r.label} ${keys}`).toBe(r.action);
  const all: Record<Action, true> = {
    undo: true, redo: true, zoomFit: true, zoom100: true, zoomSelection: true, toolSelect: true, toolHand: true, toolRect: true,
    toolEllipse: true, toolLine: true, toolArrow: true, toolPen: true, toolText: true, toolBrush: true, toolEyedropper: true, toolBone: true, toolWeights: true, open: true, save: true, export: true, group: true, ungroup: true,
    duplicate: true, delete: true, importSvg: true, play: true, prevFrame: true, nextFrame: true, preview: true, commandPalette: true, shortcuts: true,
    selectAll: true, bringToFront: true, bringForward: true, sendBackward: true, sendToBack: true, flipHorizontal: true, flipVertical: true, copyStyle: true, pasteStyle: true,
  };
  expect(new Set(rows.map((r) => r.action))).toEqual(new Set(Object.keys(all)));
});

it('finds a shortcut by name and closes on Escape', () => {
  const onClose = vi.fn();
  render(<ShortcutsDialog onClose={onClose} />);
  fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'dupl' } });
  expect(screen.getAllByRole('term').map((t) => t.textContent)).toEqual(['Duplicate']);
  fireEvent.keyDown(document.body, { key: 'Escape' });
  expect(onClose).toHaveBeenCalledOnce();
});

const steps = { drawn: false, animated: false, playing: false };
const done = () => screen.getAllByRole('listitem').map((li) => li.dataset.done === 'true');

it('ticks the steps as they happen and keeps a step that was done once', () => {
  const { rerender } = render(<GuideCard {...steps} onShortcuts={() => {}} />);
  expect(done()).toEqual([false, false, false]);
  rerender(<GuideCard drawn animated playing onShortcuts={() => {}} />);
  expect(done()).toEqual([true, true, true]);
  rerender(<GuideCard drawn animated playing={false} onShortcuts={() => {}} />);
  expect(done()).toEqual([true, true, true]);
});

it('stays away once closed', () => {
  const { unmount } = render(<GuideCard {...steps} onShortcuts={() => {}} />);
  fireEvent.click(screen.getByRole('button', { name: 'Close guide' }));
  expect(screen.queryByRole('complementary')).toBeNull();
  unmount();
  render(<GuideCard {...steps} onShortcuts={() => {}} />);
  expect(screen.queryByRole('complementary')).toBeNull();
});
