import type { Clip, CopiedKeyframe, CopiedTrack, ImportReport, KeyframeClip, NewObject } from '../core/types';

/** The core's import limit (`MAX_BYTES`, 16 MiB). A longer string is over it in UTF-8 too: checked before the WASM copy. */
export const MAX_SVG_BYTES = 16 * 1024 * 1024;
export const TOO_BIG = 'the file is over 16 MiB';

export type ReadClip =
  | { kind: 'nodes'; objects: NewObject[]; source?: string; keyframes?: CopiedTrack[] }
  | { kind: 'keyframes'; keyframes: CopiedKeyframe[] }
  | { kind: 'svg'; svg: string }
  | null;

export const clipText = (clip: Clip | KeyframeClip): string => JSON.stringify(clip);

/** Clipboard text as SVG (it trims to start with `<svg` or `<?xml`), a vbie clip, or null. */
export function readClip(text: string): ReadClip {
  const head = text.trimStart();
  if (head.startsWith('<svg') || head.startsWith('<?xml')) return { kind: 'svg', svg: text };
  if (text.length > MAX_SVG_BYTES) return null; // no clip of ours is that large: skip the parse
  let j: unknown;
  try {
    j = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof j !== 'object' || j === null) return null;
  const tag = j as { vbie?: unknown; version?: unknown };
  if (tag.version !== 1) return null;
  if (tag.vbie === 'keyframes') {
    const k = j as Partial<KeyframeClip>;
    if (!Array.isArray(k.keyframes)) return null;
    return { kind: 'keyframes', keyframes: k.keyframes };
  }
  if (tag.vbie !== 'nodes') return null;
  const c = j as Partial<Clip>;
  if (!Array.isArray(c.objects)) return null;
  return {
    kind: 'nodes',
    objects: c.objects,
    ...(typeof c.source === 'string' && { source: c.source }),
    ...(Array.isArray(c.keyframes) && c.keyframes.length > 0 && { keyframes: c.keyframes }),
  };
}

const count = (n: number, key: string) => `${n} ${key}${n === 1 ? '' : 's'}`;

/** 'Imported 3 paths' or 'Imported 1 path; skipped 2 filters, 1 mask' (skipped keys in report order). */
export function importMessage(r: ImportReport): string {
  const skipped = Object.entries(r.skipped).map(([key, n]) => count(n, key));
  return `Imported ${count(r.paths, 'path')}${skipped.length ? `; skipped ${skipped.join(', ')}` : ''}`;
}
