import { describe, expect, it } from 'vitest';
import { allowedInPreview, allowedWhileDragging, keepsPlaying, shortcut, type Action } from '../src/app/shortcuts';

const k = (key: string, code: string, mods: { shift?: boolean; alt?: boolean; mod?: boolean } = {}) =>
  ({ key, code, shift: false, alt: false, mod: false, ...mods });

describe('shortcut', () => {
  it('maps_figma_shortcuts', () => {
    const rows: [ReturnType<typeof k>, Action | null][] = [
      [k('z', 'KeyZ', { mod: true }), 'undo'],
      [k('Z', 'KeyZ', { mod: true, shift: true }), 'redo'],
      [k('!', 'Digit1', { shift: true }), 'zoomFit'],
      [k(')', 'Digit0', { shift: true }), 'zoom100'],
      [k('@', 'Digit2', { shift: true }), 'zoomSelection'],
      [k('v', 'KeyV'), 'toolSelect'],
      [k('V', 'KeyV'), 'toolSelect'],
      [k('h', 'KeyH'), 'toolHand'],
      [k('r', 'KeyR'), 'toolRect'],
      [k('o', 'KeyO'), 'toolEllipse'],
      [k('l', 'KeyL'), 'toolLine'],
      [k('L', 'KeyL', { shift: true }), 'toolArrow'],
      [k('p', 'KeyP'), 'toolPen'],
      [k('P', 'KeyP', { shift: true }), 'toolBrush'],
      [k('t', 'KeyT'), 'toolText'],
      [k('i', 'KeyI'), 'toolEyedropper'],
      [k('b', 'KeyB'), 'toolBone'],
      [k('B', 'KeyB', { shift: true }), 'toolWeights'],
      [k('O', 'KeyO', { mod: true }), 'open'],
      [k('o', 'KeyO', { mod: true }), 'open'],
      [k('s', 'KeyS', { mod: true }), 'save'],
      [k('E', 'KeyE', { mod: true, shift: true }), 'export'],
      [k('g', 'KeyG', { mod: true }), 'group'],
      [k('G', 'KeyG', { mod: true, shift: true }), 'ungroup'],
      [k('d', 'KeyD', { mod: true }), 'duplicate'],
      [k('K', 'KeyK', { mod: true, shift: true }), 'importSvg'],
      [k('k', 'KeyK', { mod: true }), 'commandPalette'],
      [k('Backspace', 'Backspace'), 'delete'],
      [k('Delete', 'Delete'), 'delete'],
      [k('Backspace', 'Backspace', { mod: true }), null],
      [k('v', 'KeyV', { mod: true }), null],
      [k('1', 'Digit1'), null],
      [k('h', 'KeyH', { alt: true }), null],
      [k('constructor', ''), null],
      [k('Enter', 'Enter'), 'play'],
      [k('k', 'KeyK'), 'play'],
      [k('K', 'KeyK'), 'play'],
      [k(',', 'Comma'), 'prevFrame'],
      [k('.', 'Period'), 'nextFrame'],
      [k('б', 'Comma'), 'prevFrame'], // by code: layout independent
      [k('<', 'Comma', { shift: true }), null],
      [k('v', 'Period'), 'toolSelect'], // Dvorak V sits on the Period key: the letter wins
      [k('ArrowLeft', 'ArrowLeft'), null], // the tool nudges
      [k('ArrowRight', 'ArrowRight'), null],
      [k(' ', 'Space', { shift: true }), 'preview'],
      [k(' ', 'Space'), null],
      [k('ç', 'KeyC', { mod: true, alt: true }), 'copyStyle'],
      [k('√', 'KeyV', { mod: true, alt: true }), 'pasteStyle'],
      [k('z', 'KeyZ', { mod: true, alt: true }), null],
      [k('a', 'KeyA', { mod: true }), 'selectAll'],
      [k('H', 'KeyH', { shift: true }), 'flipHorizontal'],
      [k('V', 'KeyV', { shift: true }), 'flipVertical'],
      [k(']', 'BracketRight'), 'bringToFront'],
      [k('+', 'BracketRight', { mod: true }), null], // German: the browser's zoom
      [k('[', 'BracketLeft'), 'sendToBack'],
      [k(']', 'BracketRight', { mod: true }), 'bringForward'],
      [k('[', 'BracketLeft', { mod: true }), 'sendBackward'],
    ];
    for (const [input, action] of rows) expect([input, shortcut(input)]).toEqual([input, action]);
  });

  it('only_camera_actions_run_while_dragging', () => {
    const all: Action[] = ['undo', 'redo', 'zoomFit', 'zoom100', 'zoomSelection', 'toolSelect', 'toolHand', 'toolRect', 'toolEllipse', 'toolLine', 'toolArrow', 'toolPen', 'toolText', 'toolBrush', 'toolEyedropper', 'toolBone', 'toolWeights', 'open', 'save', 'export', 'group', 'ungroup', 'duplicate', 'delete', 'importSvg', 'play', 'prevFrame', 'nextFrame', 'preview', 'commandPalette',
      'selectAll', 'bringToFront', 'bringForward', 'sendBackward', 'sendToBack', 'flipHorizontal', 'flipVertical', 'copyStyle', 'pasteStyle'];
    expect(all.filter(allowedWhileDragging)).toEqual(['zoomFit', 'zoom100', 'zoomSelection']);
  });

  it('play_is_blocked_while_dragging', () => {
    expect(allowedWhileDragging('play')).toBe(false);
    expect(allowedWhileDragging('prevFrame')).toBe(false);
    expect(allowedWhileDragging('nextFrame')).toBe(false);
  });

  it('preview_allows_only_camera_and_preview', () => {
    expect(allowedInPreview('zoomFit')).toBe(true);
    expect(allowedInPreview('zoom100')).toBe(true);
    expect(allowedInPreview('zoomSelection')).toBe(true);
    expect(allowedInPreview('preview')).toBe(true);
    expect(allowedInPreview('commandPalette')).toBe(true);
    expect(allowedInPreview('undo')).toBe(false);
    expect(allowedInPreview('delete')).toBe(false);
    expect(allowedInPreview('play')).toBe(false);
    expect(allowedInPreview('toolRect')).toBe(false);
    expect(keepsPlaying(k(' ', 'Space', { shift: true }))).toBe(true);
    expect(keepsPlaying(k('k', 'KeyK', { mod: true }))).toBe(true);
  });
});
