import type { Clip, ImportReport, NewObject } from '../core/types';

/** The core's import limit (`MAX_BYTES`, 16 MiB). A longer string is over it in UTF-8 too: checked before the WASM copy. */
export const MAX_SVG_BYTES = 16 * 1024 * 1024;
export const TOO_BIG = 'the file is over 16 MiB';

export type ReadClip = { kind: 'nodes'; objects: NewObject[]; source?: string } | { kind: 'svg'; svg: string } | null;

export const clipText = (clip: Clip): string => JSON.stringify(clip);

/** Clipboard text as SVG (it trims to start with `<svg` or `<?xml`), a vbie node clip, or null (Call 22). */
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
  const c = j as Partial<Clip>;
  if (c.vbie !== 'nodes' || c.version !== 1 || !Array.isArray(c.objects)) return null;
  return { kind: 'nodes', objects: c.objects, ...(typeof c.source === 'string' && { source: c.source }) };
}

const count = (n: number, key: string) => `${n} ${key}${n === 1 ? '' : 's'}`;

/** 'Imported 3 paths' or 'Imported 1 path; skipped 2 filters, 1 mask' (skipped keys in report order). */
export function importMessage(r: ImportReport): string {
  const skipped = Object.entries(r.skipped).map(([key, n]) => count(n, key));
  return `Imported ${count(r.paths, 'path')}${skipped.length ? `; skipped ${skipped.join(', ')}` : ''}`;
}
