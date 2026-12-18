import type { FigmaImportReport } from '../core/types';

export const MAX_FIGMA_BYTES = 8 * 1024 * 1024;
export const FIGMA_TOO_BIG = 'Figma JSON is over 8 MiB.';

/** Concise toast summary after importing a Figma JSON payload. */
export function figmaImportMessage(report: FigmaImportReport): string {
  const parts = [`Imported ${report.nodes} node${report.nodes === 1 ? '' : 's'}`];
  if (report.layouts > 0) parts.push(`${report.layouts} layout${report.layouts === 1 ? '' : 's'}`);
  if (report.effects > 0) parts.push(`${report.effects} effect${report.effects === 1 ? '' : 's'}`);
  const skipped = Object.entries(report.skipped);
  if (skipped.length > 0) {
    parts.push(`skipped: ${skipped.map(([k, n]) => `${n} ${k}`).join(', ')}`);
  }
  return parts.join(' · ');
}
