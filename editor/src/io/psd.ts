import type { PsdImportReport } from '../core/types';

export const MAX_PSD_BYTES = 64 * 1024 * 1024;
export const PSD_TOO_BIG = 'The PSD is over 64 MiB.';

const NAMES: Record<string, string> = {
  blendMode: 'blend mode', clipping: 'clipping mask', feather: 'mask feather', folderMask: 'folder mask', resolution: 'full resolution',
};

/** Toast summary after a PSD import: what came in, what was left out and what lost a feature. */
export function psdImportMessage({ layers, skipped, simplified }: PsdImportReport): string {
  const counts = (map: Record<string, number>) => Object.entries(map).map(([k, n]) => `${n} ${NAMES[k] ?? k}`).join(', ');
  const parts = [`Imported ${layers.length} layer${layers.length === 1 ? '' : 's'}`];
  if (Object.keys(skipped).length > 0) parts.push(`skipped: ${counts(skipped)}`);
  if (Object.keys(simplified).length > 0) parts.push(`not applied: ${counts(simplified)}`);
  return parts.join(' · ');
}
