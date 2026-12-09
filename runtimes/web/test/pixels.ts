import { readFileSync } from 'node:fs';

export interface Tolerance {
  maxChannelDiff: number;
  maxBeyondPermille: number;
}
export const DEFAULT_TOLERANCE: Tolerance = { maxChannelDiff: 8, maxBeyondPermille: 5 };

const goldenImg = new URL('../../../fixtures/golden-img/', import.meta.url);

const premul = (c: number, a: number) => Math.floor((c * a + 127) / 255);

/** Straight RGBA8 in; compares premultiplied (c * a + 127) / 255 floored. */
export function countBeyond(a: Uint8ClampedArray, b: Uint8ClampedArray, maxChannelDiff: number): number {
  let beyond = 0;
  for (let i = 0; i < a.length; i += 4) {
    const aa = a[i + 3];
    const ba = b[i + 3];
    let off = Math.abs(aa - ba) > maxChannelDiff;
    for (let k = 0; k < 3 && !off; k++) off = Math.abs(premul(a[i + k], aa) - premul(b[i + k], ba)) > maxChannelDiff;
    if (off) beyond++;
  }
  return beyond;
}

export function passes(beyond: number, width: number, height: number, t: Tolerance): boolean {
  return beyond * 1000 <= t.maxBeyondPermille * width * height;
}

/** `overrides.json` entry for a fixture directory (both fields required, `reason` ignored), else the default. */
export function tolerance(dir: string, all: Record<string, unknown> = overrides()): Tolerance {
  const e = all[dir] as Partial<Tolerance> | undefined;
  if (e === undefined) return DEFAULT_TOLERANCE;
  if (!Number.isFinite(e?.maxChannelDiff) || !Number.isFinite(e?.maxBeyondPermille)) {
    throw new Error(`bad tolerance for ${dir}`);
  }
  return { maxChannelDiff: e.maxChannelDiff as number, maxBeyondPermille: e.maxBeyondPermille as number };
}

export function overrides(): Record<string, unknown> {
  return JSON.parse(readFileSync(new URL('overrides.json', goldenImg), 'utf8'));
}
