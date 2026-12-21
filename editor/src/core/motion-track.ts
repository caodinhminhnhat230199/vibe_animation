/**
 * Lightweight point tracking on grayscale video samples (Q12):
 * tracks the moving subject centroid plus up to 6 Shi–Tomasi corners with 7×7 SAD block matching,
 * smooths trajectories, and formats a bounded summary fitting the gateway's 2000-char timing limit.
 */
import type { LumaSample } from './motion-timing';

export interface TrackPoint { t: number; x: number; y: number }
export interface Trajectory { label: string; points: TrackPoint[] }

const NOISE = 10;
const MAX_CORNERS = 6;
const MAX_SAMPLES = 12;
const MAX_SUMMARY_POINTS = 6;
const PATCH_HALF = 3; // 7x7 SAD block
const MIN_CORNER_DIST = 6;
const MIN_CORNER_SCORE = 400;
const MIN_PATCH_VAR = 25;
const MAX_SAD_PER_PIXEL = 45;

function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

/** Fast temporal-median background built from up to 5 evenly-spaced samples. */
function medianBackground(samples: readonly LumaSample[], pixels: number): Uint8Array {
  const count = Math.min(5, samples.length);
  const picks: Uint8Array[] = [];
  for (let i = 0; i < count; i++) {
    const idx = count === 1 ? 0 : Math.round((i * (samples.length - 1)) / (count - 1));
    picks.push(samples[idx]!.luma);
  }
  const bg = new Uint8Array(pixels);
  const vals = new Uint8Array(count);
  const mid = count >> 1;
  for (let p = 0; p < pixels; p++) {
    for (let k = 0; k < count; k++) vals[k] = picks[k]![p]!;
    vals.sort();
    bg[p] = vals[mid]!;
  }
  return bg;
}

function flatBackdrop(background: Uint8Array, width: number, height: number): number | undefined {
  const edge = new Uint32Array(256);
  const perimeter = 2 * (width + height - 2);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (x === 0 || y === 0 || x === width - 1 || y === height - 1) edge[background[y * width + x]!]++;
    }
  }
  const luma = edge.indexOf(Math.max(...edge));
  let edgeHits = 0;
  for (let v = Math.max(0, luma - NOISE); v <= Math.min(255, luma + NOISE); v++) edgeHits += edge[v]!;
  if (edgeHits < 0.9 * perimeter) return undefined;
  const areaHits = background.reduce((hits, v) => hits + Number(Math.abs(v - luma) <= NOISE), 0);
  return areaHits >= 0.8 * background.length ? luma : undefined;
}

interface Bbox { minX: number; minY: number; maxX: number; maxY: number; count: number }

function movingRegion(luma: Uint8Array, ref: Uint8Array, width: number, height: number): { cx: number; cy: number; bbox: Bbox } | undefined {
  let sumX = 0;
  let sumY = 0;
  let count = 0;
  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < height; y++) {
    const row = y * width;
    for (let x = 0; x < width; x++) {
      const p = row + x;
      if (Math.abs(luma[p]! - ref[p]!) <= NOISE) continue;
      sumX += x;
      sumY += y;
      count++;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (count === 0) return undefined;
  return { cx: (sumX / count) + 0.5, cy: (sumY / count) + 0.5, bbox: { minX, minY, maxX, maxY, count } };
}

/** 3x3 Sobel + 5x5 structure-tensor min-eigenvalue (Shi–Tomasi) corners inside a dilated moving bbox. */
function detectCorners(luma: Uint8Array, width: number, height: number, bbox: Bbox): Array<{ x: number; y: number }> {
  const pad = PATCH_HALF + 2;
  const x0 = clamp(bbox.minX - 4, pad, width - 1 - pad);
  const y0 = clamp(bbox.minY - 4, pad, height - 1 - pad);
  const x1 = clamp(bbox.maxX + 4, pad, width - 1 - pad);
  const y1 = clamp(bbox.maxY + 4, pad, height - 1 - pad);
  if (x1 < x0 || y1 < y0) return [];

  const gx = new Float32Array(width * height);
  const gy = new Float32Array(width * height);
  const ix0 = Math.max(1, x0 - 2);
  const iy0 = Math.max(1, y0 - 2);
  const ix1 = Math.min(width - 2, x1 + 2);
  const iy1 = Math.min(height - 2, y1 + 2);
  for (let y = iy0; y <= iy1; y++) {
    for (let x = ix0; x <= ix1; x++) {
      const at = (ox: number, oy: number) => luma[(y + oy) * width + (x + ox)]!;
      const idx = y * width + x;
      gx[idx] = -at(-1, -1) + at(1, -1) - 2 * at(-1, 0) + 2 * at(1, 0) - at(-1, 1) + at(1, 1);
      gy[idx] = -at(-1, -1) - 2 * at(0, -1) - at(1, -1) + at(-1, 1) + 2 * at(0, 1) + at(1, 1);
    }
  }

  const cands: Array<{ x: number; y: number; score: number }> = [];
  for (let y = y0; y <= y1; y++) {
    for (let x = x0; x <= x1; x++) {
      let sxx = 0;
      let syy = 0;
      let sxy = 0;
      for (let dy = -2; dy <= 2; dy++) {
        for (let dx = -2; dx <= 2; dx++) {
          const i = (y + dy) * width + (x + dx);
          const a = gx[i]!;
          const b = gy[i]!;
          sxx += a * a;
          syy += b * b;
          sxy += a * b;
        }
      }
      const trace = sxx + syy;
      const disc = Math.sqrt(Math.max(0, (sxx - syy) * (sxx - syy) + 4 * sxy * sxy));
      const minEig = 0.5 * (trace - disc) / 25;
      if (minEig >= MIN_CORNER_SCORE) cands.push({ x, y, score: minEig });
    }
  }
  cands.sort((a, b) => b.score - a.score);
  const picked: Array<{ x: number; y: number }> = [];
  for (const c of cands) {
    if (picked.length >= MAX_CORNERS) break;
    if (picked.every((p) => Math.hypot(p.x - c.x, p.y - c.y) >= MIN_CORNER_DIST)) {
      picked.push({ x: c.x, y: c.y });
    }
  }
  return picked;
}

function patchVariance(img: Uint8Array, width: number, cx: number, cy: number): number {
  let sum = 0;
  let sum2 = 0;
  let n = 0;
  for (let dy = -PATCH_HALF; dy <= PATCH_HALF; dy++) {
    const row = (cy + dy) * width;
    for (let dx = -PATCH_HALF; dx <= PATCH_HALF; dx++) {
      const v = img[row + cx + dx]!;
      sum += v;
      sum2 += v * v;
      n++;
    }
  }
  const mean = sum / n;
  return sum2 / n - mean * mean;
}

function sadAt(prev: Uint8Array, curr: Uint8Array, width: number, px: number, py: number, cx: number, cy: number): number {
  let sad = 0;
  for (let dy = -PATCH_HALF; dy <= PATCH_HALF; dy++) {
    const pr = (py + dy) * width + px;
    const cr = (cy + dy) * width + cx;
    for (let dx = -PATCH_HALF; dx <= PATCH_HALF; dx++) {
      sad += Math.abs(prev[pr + dx]! - curr[cr + dx]!);
    }
  }
  return sad;
}

function parabolicOffset(left: number, mid: number, right: number): number {
  const denom = left - 2 * mid + right;
  if (denom <= 1e-6) return 0;
  return clamp((0.5 * (left - right)) / denom, -0.5, 0.5);
}

function trackCornerStep(
  prev: Uint8Array,
  curr: Uint8Array,
  width: number,
  height: number,
  x: number,
  y: number,
  search: number,
): { x: number; y: number } | undefined {
  const ix = Math.round(x);
  const iy = Math.round(y);
  const minC = PATCH_HALF;
  const maxX = width - 1 - PATCH_HALF;
  const maxY = height - 1 - PATCH_HALF;
  if (ix < minC || ix > maxX || iy < minC || iy > maxY) return undefined;
  if (patchVariance(prev, width, ix, iy) < MIN_PATCH_VAR) return undefined;

  const sx0 = Math.max(minC, ix - search);
  const sx1 = Math.min(maxX, ix + search);
  const sy0 = Math.max(minC, iy - search);
  const sy1 = Math.min(maxY, iy + search);
  let bestX = ix;
  let bestY = iy;
  let bestSad = Infinity;
  for (let cy = sy0; cy <= sy1; cy++) {
    for (let cx = sx0; cx <= sx1; cx++) {
      const s = sadAt(prev, curr, width, ix, iy, cx, cy);
      if (s < bestSad) {
        bestSad = s;
        bestX = cx;
        bestY = cy;
      }
    }
  }
  if (bestSad / 49 > MAX_SAD_PER_PIXEL) return undefined;

  let ox = 0;
  let oy = 0;
  if (bestX > minC && bestX < maxX) {
    ox = parabolicOffset(
      sadAt(prev, curr, width, ix, iy, bestX - 1, bestY),
      bestSad,
      sadAt(prev, curr, width, ix, iy, bestX + 1, bestY),
    );
  }
  if (bestY > minC && bestY < maxY) {
    oy = parabolicOffset(
      sadAt(prev, curr, width, ix, iy, bestX, bestY - 1),
      bestSad,
      sadAt(prev, curr, width, ix, iy, bestX, bestY + 1),
    );
  }
  return { x: bestX + ox, y: bestY + oy };
}

function smoothAndResample(raw: readonly TrackPoint[], maxPoints: number): TrackPoint[] {
  if (raw.length <= 2) return [...raw];
  const smoothed = raw.map((p, i) => {
    if (i === 0 || i === raw.length - 1) return p;
    const prev = raw[i - 1]!;
    const next = raw[i + 1]!;
    const x = 0.25 * prev.x + 0.5 * p.x + 0.25 * next.x;
    const y = 0.25 * prev.y + 0.5 * p.y + 0.25 * next.y;
    // Smooth jitter without blending the two sides of an abrupt change.
    return Math.hypot(x - p.x, y - p.y) <= 0.015 ? { t: p.t, x, y } : p;
  });
  if (smoothed.length <= maxPoints) return smoothed;
  const out: TrackPoint[] = [];
  for (let i = 0; i < maxPoints; i++) {
    const idx = Math.round((i * (smoothed.length - 1)) / (maxPoints - 1));
    out.push(smoothed[idx]!);
  }
  return out;
}

function travel(points: readonly TrackPoint[]): number {
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    total += Math.hypot(points[i]!.x - points[i - 1]!.x, points[i]!.y - points[i - 1]!.y);
  }
  return total;
}

/** Tracks the moving centroid and up to 6 corners across `samples` into normalized `0..1` trajectories. */
export function trackMotion(samples: readonly LumaSample[], width: number, height: number): Trajectory[] {
  if (samples.length < 3 || width < 8 || height < 8) return [];
  const pixels = width * height;
  const bg = medianBackground(samples, pixels);
  // Long holds can paint the subject into the temporal median. A nearly
  // uniform backdrop can be recovered from the border without that ghost.
  const flat = flatBackdrop(bg, width, height);
  if (flat !== undefined) bg.fill(flat);
  const centroidRaw: TrackPoint[] = [];
  let cornerStart = -1;
  let cornerBbox: Bbox | undefined;

  for (let i = 0; i < samples.length; i++) {
    let region = movingRegion(samples[i]!.luma, bg, width, height);
    if (!region && flat === undefined && i > 0) region = movingRegion(samples[i]!.luma, samples[i - 1]!.luma, width, height);
    if (!region) continue;
    centroidRaw.push({ t: samples[i]!.time, x: region.cx / width, y: region.cy / height });
    if (cornerStart < 0 && region.bbox.count >= 4) {
      cornerStart = i;
      cornerBbox = region.bbox;
    }
  }

  const trajectories: Trajectory[] = [];
  if (centroidRaw.length >= 2) {
    trajectories.push({ label: 'centroid', points: smoothAndResample(centroidRaw, MAX_SAMPLES) });
  }

  if (cornerStart >= 0 && cornerBbox && cornerStart + 1 < samples.length) {
    const search = clamp(Math.round(Math.max(width, height) * 0.15), 8, 20);
    const seeds = detectCorners(samples[cornerStart]!.luma, width, height, cornerBbox);
    const corners: Trajectory[] = [];
    for (let s = 0; s < seeds.length; s++) {
      let curX = seeds[s]!.x;
      let curY = seeds[s]!.y;
      const track: TrackPoint[] = [{ t: samples[cornerStart]!.time, x: curX / width, y: curY / height }];
      for (let i = cornerStart + 1; i < samples.length; i++) {
        const next = trackCornerStep(samples[i - 1]!.luma, samples[i]!.luma, width, height, curX, curY, search);
        if (!next) break;
        curX = next.x;
        curY = next.y;
        track.push({ t: samples[i]!.time, x: curX / width, y: curY / height });
      }
      if (track.length >= 3) {
        const resampled = smoothAndResample(track, MAX_SAMPLES);
        if (travel(resampled) >= 0.01) {
          corners.push({ label: `p${corners.length + 1}`, points: resampled });
        }
      }
    }
    corners.sort((a, b) => travel(b.points) - travel(a.points));
    trajectories.push(...corners);
  }
  return trajectories;
}

const f2 = (v: number) => clamp(v, 0, 1).toFixed(2);

function resample(points: readonly TrackPoint[], maxPoints: number): TrackPoint[] {
  if (points.length <= maxPoints) return [...points];
  return Array.from({ length: maxPoints }, (_, i) => points[Math.round((i * (points.length - 1)) / (maxPoints - 1))]!);
}

/** Formats trajectories compactly while guaranteeing length <= `maxChars` without mid-token truncation. */
export function formatTrajectories(trajectories: readonly Trajectory[], maxChars: number): string {
  if (trajectories.length === 0 || maxChars < 40) return '';
  const prefix = 'Trajectories (norm x,y): ';
  const tracks = trajectories.slice(0, MAX_SUMMARY_POINTS);
  let best: string[] = [];
  for (const sampleCap of [12, 8, 6, 4]) {
    const parts: string[] = [];
    for (const traj of tracks) {
      const pts = resample(traj.points, sampleCap);
      const entry = `${traj.label} (${pts.map((p) => `${p.t.toFixed(2)}:${f2(p.x)},${f2(p.y)}`).join('->')})`;
      const candidate = prefix + [...parts, entry].join('; ');
      if (candidate.length <= maxChars) parts.push(entry);
      else break;
    }
    if (parts.length === tracks.length) return prefix + parts.join('; ');
    if (parts.length > best.length) best = parts;
  }
  return best.length ? prefix + best.join('; ') : '';
}
