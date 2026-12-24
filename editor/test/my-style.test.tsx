// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { bytesToBase64 } from '../src/core/default-font';
import { colorsOf, MAX_COLORS, myStyle, saveStyle, styleForAgent } from '../src/core/my-style';
import { StyleDialog } from '../src/panels/StyleDialog';

const none = { colors: [], font: null, tempo: null, notes: '', forAgent: true };
beforeEach(() => {
  localStorage.clear();
  saveStyle(none);
});
afterEach(cleanup);

it('says nothing to the agent until there is a style, or when turned off', () => {
  expect(styleForAgent(myStyle.get())).toBe('');
  saveStyle({ colors: ['#ff0055'], tempo: 'calm', notes: 'No outlines' });
  expect(styleForAgent(myStyle.get())).toMatch(/^\[.*colors #FF0055; motion calm.*; notes: No outlines\]\n$/);
  saveStyle({ forAgent: false });
  expect(styleForAgent(myStyle.get())).toBe('');
});

it('reads back what was saved and drops anything malformed', async () => {
  localStorage.setItem('vbie.my-style', JSON.stringify({ colors: ['#112233', 'red', 4], tempo: 'constructor', notes: 7 }));
  vi.resetModules();
  const fresh = await import('../src/core/my-style');
  expect(fresh.myStyle.get()).toEqual({ ...none, colors: ['#112233'] });
});

it('finds the colors a file uses most and leaves out invisible ones', () => {
  const paint = (color: string) => ({ type: 'SolidColor', color });
  expect(colorsOf({ a: [paint('#FF112233'), paint('#80445566'), paint('#FF445566'), paint('#00FFFFFF')] })).toEqual(['#445566', '#112233']);
});

const open = (props: Partial<Parameters<typeof StyleDialog>[0]> = {}) =>
  render(<StyleDialog fileColors={() => ['#112233', '#445566']} checkFont={() => {}} onClose={() => {}} {...props} />);

it('adds the colors of the file once, up to the limit', () => {
  open();
  const add = screen.getByRole('button', { name: /file’s colors/ });
  fireEvent.click(add);
  fireEvent.click(add);
  expect(myStyle.get().colors).toEqual(['#112233', '#445566']);
  fireEvent.click(screen.getByRole('button', { name: 'Remove color 1' }));
  expect(myStyle.get().colors).toEqual(['#445566']);
  saveStyle({ colors: Array.from({ length: 20 }, (_, i) => `#0000${String(i + 10)}`) });
  expect(myStyle.get().colors).toHaveLength(MAX_COLORS);
});

it('takes a font the core accepts and reports one it refuses', async () => {
  const file = new File([new Uint8Array([1, 2, 3])], 'Brand Sans.ttf');
  const { unmount } = open();
  fireEvent.change(screen.getByLabelText('Font for new text'), { target: { files: [file] } });
  await waitFor(() => expect(myStyle.get().font).toEqual({ name: 'Brand Sans', bytes: bytesToBase64(new Uint8Array([1, 2, 3])) }));
  unmount();
  open({ checkFont: () => { throw new Error('not a font'); } });
  fireEvent.change(screen.getByLabelText('Font for new text'), { target: { files: [new File(['x'], 'Bad.ttf')] } });
  expect((await screen.findByRole('alert')).textContent).toBe('not a font');
  expect(myStyle.get().font?.name).toBe('Brand Sans');
});
