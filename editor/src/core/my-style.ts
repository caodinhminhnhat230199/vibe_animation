import { browserValue } from '../io/session';
import { createStore, type Store } from '../store/store';

/** How the user's motion feels; `time` and `strength` scale the ready-made motions. */
export const TEMPOS = {
  calm: { label: 'Calm', time: 1.5, strength: 0.7, words: 'calm: slow, soft easing, small movements, no bounce' },
  snappy: { label: 'Snappy', time: 0.7, strength: 1, words: 'snappy: short, quick ease-out, little overshoot' },
  playful: { label: 'Playful', time: 1, strength: 1.5, words: 'playful: springy, clear overshoot, squash and stretch' },
} as const;
export type Tempo = keyof typeof TEMPOS;
export interface StyleFont { name: string; bytes: string } // base64
/** The look every file shares: colors '#RRGGBB', the font new text starts with, the tempo and a few words. */
export interface MyStyle {
  colors: string[]; font: StyleFont | null; tempo: Tempo | null; notes: string;
  /** Tell the AI Agent about it. */
  forAgent: boolean;
}

export const MAX_COLORS = 12;
export const MAX_NOTES = 400;
const MAX_FONT_NAME = 80;
const STORAGE = 'vbie.my-style';
const FONT_KEY = 'style-font';
const EMPTY: MyStyle = { colors: [], font: null, tempo: null, notes: '', forAgent: true };

/** Everything but the font, which is too big for localStorage. */
function load(): MyStyle {
  try {
    const v = JSON.parse(localStorage.getItem(STORAGE) ?? '{}') as Partial<Record<keyof MyStyle, unknown>> | null;
    return {
      colors: Array.isArray(v?.colors) ? v.colors.filter((c): c is string => typeof c === 'string' && /^#[0-9A-F]{6}$/i.test(c)).slice(0, MAX_COLORS) : [],
      font: null,
      tempo: typeof v?.tempo === 'string' && Object.hasOwn(TEMPOS, v.tempo) ? v.tempo as Tempo : null,
      notes: typeof v?.notes === 'string' ? v.notes.slice(0, MAX_NOTES) : '',
      forAgent: v?.forAgent !== false,
    };
  } catch {
    return EMPTY;
  }
}

/** One style per browser, shared by every tab of the editor. */
export const myStyle: Store<MyStyle> = createStore(load());

/** Reads the saved font; until then new text gets the default one. */
export async function loadStyleFont(): Promise<void> {
  const font = await browserValue.load(FONT_KEY) as Partial<StyleFont> | null | undefined;
  if (typeof font?.name === 'string' && typeof font.bytes === 'string' && myStyle.get().font === null) {
    myStyle.set({ font: { name: font.name, bytes: font.bytes } });
  }
}

/** Changes the style and keeps it for the next visit. */
export function saveStyle(patch: Partial<MyStyle>): void {
  myStyle.set({
    ...patch,
    ...(patch.colors && { colors: [...new Set(patch.colors.map((c) => c.toUpperCase()))].slice(0, MAX_COLORS) }),
    ...(patch.notes !== undefined && { notes: patch.notes.slice(0, MAX_NOTES) }),
  });
  const { font, ...rest } = myStyle.get();
  try { localStorage.setItem(STORAGE, JSON.stringify(rest)); } catch { /* kept for this session only */ }
  if ('font' in patch) void browserValue.save(FONT_KEY, font);
}

/** The style in words for the agent; '' when there is nothing to say or the user turned it off. */
export function styleForAgent({ colors, font, tempo, notes, forAgent }: MyStyle): string {
  const parts = [
    colors.length > 0 && `colors ${colors.join(' ')}`,
    font && `text in the font ${JSON.stringify(font.name.slice(0, MAX_FONT_NAME))} (attached by default)`,
    tempo && `motion ${TEMPOS[tempo].words}`,
    notes.trim() && `notes: ${notes.trim()}`,
  ].filter(Boolean);
  return forAgent && parts.length > 0
    ? `[The user's own style, for new work unless the request or the document sets another: ${parts.join('; ')}]\n` : '';
}

/** The colors a document uses most, as '#RRGGBB', from its summary. */
export function colorsOf(summary: Record<string, unknown>): string[] {
  const uses = new Map<string, number>();
  for (const [, alpha, rgb] of JSON.stringify(summary).matchAll(/"#([0-9A-F]{2})([0-9A-F]{6})"/gi)) {
    if (alpha !== '00') uses.set(`#${rgb!.toUpperCase()}`, (uses.get(`#${rgb!.toUpperCase()}`) ?? 0) + 1);
  }
  return [...uses].sort((a, b) => b[1] - a[1]).slice(0, MAX_COLORS).map(([color]) => color);
}
