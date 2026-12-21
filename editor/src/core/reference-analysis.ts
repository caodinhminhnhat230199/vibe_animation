import { base64Bytes, type ReferenceFrame } from './agent-reference';
import type { EditorCore } from './editor-core';

export const MAX_REFERENCE_ANALYSIS_CHARS = 600;

interface PaletteEntry { color: string; pixels: number }
interface RegionEntry { color: string; pixels: number; bounds: [number, number, number, number] }

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function fmt(n: number): string {
  return Math.max(0, Math.min(1, n)).toFixed(2).replace(/\.?0+$/, '') || '0';
}

function normBounds([x, y, w, h]: [number, number, number, number], width: number, height: number): string {
  return `[${fmt(x / width)},${fmt(y / height)},${fmt(w / width)},${fmt(h / height)}]`;
}

/**
 * Formats an `analyze_reference` report into a compact summary bounded at 600 characters:
 * top 8 hex colors with shares, subject normalized bounds, and up to 8 largest regions.
 */
export function summarizeReferenceAnalysis(report: unknown): string | undefined {
  if (!isRecord(report)) return undefined;
  if (typeof report.width !== 'number' || typeof report.height !== 'number') return undefined;
  const { width, height } = report;
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return undefined;
  if (!Array.isArray(report.palette)) return undefined;

  const palette: PaletteEntry[] = [];
  let totalPixels = 0;
  for (const item of report.palette) {
    if (isRecord(item) && typeof item.color === 'string' && typeof item.pixels === 'number'
      && Number.isFinite(item.pixels) && item.pixels > 0) {
      palette.push({ color: item.color, pixels: item.pixels });
      totalPixels += item.pixels;
    }
  }
  if (totalPixels <= 0 || palette.length === 0) return undefined;

  const colors = palette.slice(0, 8).map(({ color, pixels }) => {
    const pct = (pixels / totalPixels) * 100;
    return `${color} ${pct < 0.5 ? '<1%' : `${Math.round(pct)}%`}`;
  });

  const regions: RegionEntry[] = [];
  if (Array.isArray(report.regions)) {
    for (const item of report.regions) {
      if (isRecord(item) && typeof item.color === 'string' && typeof item.pixels === 'number'
        && Number.isFinite(item.pixels) && item.pixels > 0
        && Array.isArray(item.bounds) && item.bounds.length === 4
        && item.bounds.every((n) => typeof n === 'number' && Number.isFinite(n))
        && item.bounds[2]! > 0 && item.bounds[3]! > 0) {
        regions.push({
          color: item.color,
          pixels: item.pixels,
          bounds: item.bounds as [number, number, number, number],
        });
      }
    }
  }

  let subjectPart = '';
  if (regions.length > 0) {
    let minX = width;
    let minY = height;
    let maxX = 0;
    let maxY = 0;
    for (const { bounds: [rx, ry, rw, rh] } of regions) {
      minX = Math.min(minX, Math.max(0, rx));
      minY = Math.min(minY, Math.max(0, ry));
      maxX = Math.max(maxX, Math.min(width, rx + rw));
      maxY = Math.max(maxY, Math.min(height, ry + rh));
    }
    if (maxX > minX && maxY > minY) {
      subjectPart = ` Subject: ${normBounds([minX, minY, maxX - minX, maxY - minY], width, height)}.`;
    }
  }

  const base = `Palette: ${colors.join(', ')}.${subjectPart}`;
  if (base.length > MAX_REFERENCE_ANALYSIS_CHARS) {
    return base.slice(0, MAX_REFERENCE_ANALYSIS_CHARS);
  }
  const topRegions = regions.slice(0, 8).map(({ color, bounds }) => `${color} ${normBounds(bounds, width, height)}`);
  const kept: string[] = [];
  for (const entry of topRegions) {
    const next = [...kept, entry];
    const candidate = `${base} Regions: ${next.join(', ')}`;
    if (candidate.length > MAX_REFERENCE_ANALYSIS_CHARS) break;
    kept.push(entry);
  }
  return kept.length > 0 ? `${base} Regions: ${kept.join(', ')}` : base;
}

export function analyzeReferenceFrame(
  core: Pick<EditorCore, 'referenceTool'>,
  frame: Pick<ReferenceFrame, 'image' | 'source' | 'time' | 'format'>,
): { analysis?: string; flatArt?: boolean } {
  if (frame.time !== undefined || frame.format === 'svg') return {};
  try {
    const source = frame.source ?? base64Bytes(frame.image);
    const result = core.referenceTool('analyze_reference', { colors: 8 }, source);
    if (result.kind !== 'json') return {};
    const analysis = summarizeReferenceAnalysis(result.value);
    const flatArt = isRecord(result.value) && typeof result.value.flatArt === 'boolean'
      ? result.value.flatArt
      : undefined;
    return {
      ...(analysis ? { analysis } : {}),
      ...(flatArt !== undefined ? { flatArt } : {}),
    };
  } catch {
    return {};
  }
}
