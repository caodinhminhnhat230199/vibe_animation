import icons from '../../../spec/icons.json';

/** Icons and shapes drawn for vbie, on a 24 × 24 grid. `line` icons are strokes, so "Draw on" works on them. */
export interface Icon { name: string; group: string; kind: 'line' | 'solid'; d: string; words?: string }

/** The core's `place_icon` tool, which the dialog and the agent call, draws them from the same file. */
export const ICONS = icons as Icon[];

/** The icons whose name, group or words hold every word of `query`. */
export function findIcons(query: string): Icon[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return ICONS.filter((i) => words.every((w) => `${i.name} ${i.group} ${i.words ?? ''}`.toLowerCase().includes(w)));
}
