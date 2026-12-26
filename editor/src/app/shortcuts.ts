import type { KeyIn } from '../tools/tool';

export type Action = 'undo' | 'redo' | 'zoomFit' | 'zoom100' | 'zoomSelection' | 'toolSelect' | 'toolHand' | 'toolRect' | 'toolEllipse' | 'toolLine' | 'toolArrow' | 'toolPen' | 'toolBrush' | 'toolText' | 'toolEyedropper' | 'toolBone' | 'toolWeights' | 'open' | 'save' | 'export'
  | 'group' | 'ungroup' | 'duplicate' | 'delete' | 'importSvg' | 'play' | 'prevFrame' | 'nextFrame' | 'preview' | 'commandPalette' | 'shortcuts'
  | 'selectAll' | 'bringToFront' | 'bringForward' | 'sendBackward' | 'sendToBack' | 'flipHorizontal' | 'flipVertical' | 'copyStyle' | 'pasteStyle';

// Letters by `key.toLowerCase()`, digits by `code` (layout independent under Shift).
const PLAIN = new Map<string, Action>([
  ['v', 'toolSelect'], ['h', 'toolHand'], ['r', 'toolRect'], ['o', 'toolEllipse'], ['l', 'toolLine'], ['p', 'toolPen'], ['t', 'toolText'], ['i', 'toolEyedropper'], ['b', 'toolBone'],
  ['backspace', 'delete'], ['delete', 'delete'], ['enter', 'play'], ['k', 'play'],
]);
// ←/→ are not here: on the canvas the tool nudges with them; they step frames only while the timeline has focus.
const PLAIN_CODE = new Map<string, Action>([
  ['Comma', 'prevFrame'], ['Period', 'nextFrame'], ['BracketRight', 'bringToFront'], ['BracketLeft', 'sendToBack'],
]);
const SHIFT = new Map<string, Action>([['Digit1', 'zoomFit'], ['Digit0', 'zoom100'], ['Digit2', 'zoomSelection'], ['Space', 'preview']]);
const SHIFT_KEY = new Map<string, Action>([['l', 'toolArrow'], ['p', 'toolBrush'], ['b', 'toolWeights'], ['h', 'flipHorizontal'], ['v', 'flipVertical']]);
const MOD = new Map<string, Action>([['z', 'undo'], ['o', 'open'], ['s', 'save'], ['g', 'group'], ['d', 'duplicate'], ['k', 'commandPalette'], ['a', 'selectAll']]);
const MOD_CODE = new Map<string, Action>([['BracketRight', 'bringForward'], ['BracketLeft', 'sendBackward']]);
const MOD_SHIFT = new Map<string, Action>([['z', 'redo'], ['e', 'export'], ['g', 'ungroup'], ['k', 'importSvg']]);
// By code: on a Mac ⌥ changes the character.
const MOD_ALT = new Map<string, Action>([['KeyC', 'copyStyle'], ['KeyV', 'pasteStyle']]);

const CAMERA: ReadonlySet<Action> = new Set(['zoomFit', 'zoom100', 'zoomSelection']);

/** While a pointer drag is active only camera actions run: the rest would pull the tool or the document out from under it. */
export const allowedWhileDragging = (a: Action): boolean => CAMERA.has(a);

/** In Preview only camera actions, Command Palette and toggling/leaving Preview run. */
export const allowedInPreview = (a: Action): boolean => CAMERA.has(a) || a === 'preview' || a === 'commandPalette';

/** Figma's shortcut for a key press, or null. */
export function shortcut(k: KeyIn): Action | null {
  if (k.alt) return (k.mod && !k.shift && MOD_ALT.get(k.code)) || null;
  const key = k.key.toLowerCase();
  if (key === '?' && !k.mod) return 'shortcuts'; // by character: layouts keep it on different keys
  if (k.mod) return (k.shift ? MOD_SHIFT.get(key) : MOD.get(key) ?? ('+-='.includes(key) ? null : MOD_CODE.get(k.code))) ?? null; // ⌘+ stays the browser's zoom where + sits on a bracket key
  // The letter first: Dvorak V sits on the Period key and stays Move.
  return (k.shift ? SHIFT_KEY.get(key) ?? SHIFT.get(k.code) : PLAIN.get(key) ?? PLAIN_CODE.get(k.code)) ?? null;
}

const MODIFIERS: ReadonlySet<string> = new Set(['Shift', 'Meta', 'Control', 'Alt']);

/** Keys that leave playback running: the playback keys, camera actions and bare modifiers. Any other key may edit. */
export function keepsPlaying(k: KeyIn): boolean {
  const a = shortcut(k);
  return MODIFIERS.has(k.key) || (a !== null && (a === 'play' || a === 'prevFrame' || a === 'nextFrame' || a === 'preview' || a === 'commandPalette' || CAMERA.has(a)));
}
