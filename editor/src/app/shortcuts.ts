import type { KeyIn } from '../tools/tool';

export type Action = 'undo' | 'redo' | 'zoomFit' | 'zoom100' | 'zoomSelection' | 'toolSelect' | 'toolHand' | 'toolRect' | 'toolEllipse' | 'toolPen' | 'open' | 'save' | 'export'
  | 'group' | 'ungroup' | 'duplicate' | 'delete' | 'importSvg';

// Letters by `key.toLowerCase()`, digits by `code` (layout independent under Shift).
const PLAIN = new Map<string, Action>([
  ['v', 'toolSelect'], ['h', 'toolHand'], ['r', 'toolRect'], ['o', 'toolEllipse'], ['p', 'toolPen'],
  ['backspace', 'delete'], ['delete', 'delete'],
]);
const SHIFT = new Map<string, Action>([['Digit1', 'zoomFit'], ['Digit0', 'zoom100'], ['Digit2', 'zoomSelection']]);
const MOD = new Map<string, Action>([['z', 'undo'], ['o', 'open'], ['s', 'save'], ['g', 'group'], ['d', 'duplicate']]);
const MOD_SHIFT = new Map<string, Action>([['z', 'redo'], ['e', 'export'], ['g', 'ungroup'], ['k', 'importSvg']]);

const CAMERA: ReadonlySet<Action> = new Set(['zoomFit', 'zoom100', 'zoomSelection']);

/** While a pointer drag is active only camera actions run: the rest would pull the tool or the document out from under it. */
export const allowedWhileDragging = (a: Action): boolean => CAMERA.has(a);

/** Figma's shortcut for a key press, or null. */
export function shortcut(k: KeyIn): Action | null {
  if (k.alt) return null;
  const key = k.key.toLowerCase();
  if (k.mod) return (k.shift ? MOD_SHIFT : MOD).get(key) ?? null;
  return (k.shift ? SHIFT.get(k.code) : PLAIN.get(key)) ?? null;
}
