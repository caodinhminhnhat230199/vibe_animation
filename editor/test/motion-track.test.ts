import { describe, expect, it } from 'vitest';
import { motionTiming, type LumaSample } from '../src/core/motion-timing';
import { formatTrajectories, trackMotion } from '../src/core/motion-track';

function drawRect(luma: Uint8Array, w: number, h: number, cx: number, cy: number, half: number, value: number): void {
  for (let y = Math.max(0, Math.round(cy - half)); y <= Math.min(h - 1, Math.round(cy + half)); y++) {
    for (let x = Math.max(0, Math.round(cx - half)); x <= Math.min(w - 1, Math.round(cx + half)); x++) {
      luma[y * w + x] = value;
    }
  }
}

describe('Q12 video motion tracking', () => {
  it('tracks a dot moving along a curved path within 3% of frame size', () => {
    const w = 128;
    const h = 128;
    const truth: Array<{ t: number; x: number; y: number }> = [];
    const samples: LumaSample[] = [];
    for (let i = 0; i < 16; i++) {
      const u = i / 15;
      const t = u * 1.5;
      const cx = 24 + 80 * u;
      const cy = 64 - 28 * Math.sin(u * Math.PI);
      const luma = new Uint8Array(w * h).fill(245);
      drawRect(luma, w, h, cx, cy, 7, 25);
      samples.push({ time: t, luma });
      truth.push({ t, x: cx / w, y: cy / h });
    }
    const trajs = trackMotion(samples, w, h);
    const centroid = trajs.find((tr) => tr.label === 'centroid');
    expect(centroid).toBeDefined();
    expect(centroid!.points.length).toBeLessThanOrEqual(12);
    for (const pt of centroid!.points) {
      const nearest = truth.reduce((best, cur) => (Math.abs(cur.t - pt.t) < Math.abs(best.t - pt.t) ? cur : best));
      expect(Math.hypot(pt.x - nearest.x, pt.y - nearest.y)).toBeLessThan(0.03);
    }
  });

  it('detects and tracks strong corners of a moving textured sprite within 3%', () => {
    const w = 128;
    const h = 128;
    const samples: LumaSample[] = [];
    const startX = 28;
    const startY = 56;
    const stepX = 4;
    for (let i = 0; i < 12; i++) {
      const x0 = startX + i * stepX;
      const y0 = startY + Math.round(Math.sin(i * 0.4) * 6);
      const luma = new Uint8Array(w * h).fill(235);
      // High-contrast 24x24 checkerboard block -> strong interior & outer corners.
      for (let dy = 0; dy < 24; dy++) {
        for (let dx = 0; dx < 24; dx++) {
          luma[(y0 + dy) * w + (x0 + dx)] = ((dx >> 3) + (dy >> 3)) % 2 === 0 ? 20 : 210;
        }
      }
      samples.push({ time: i / 12, luma });
    }
    const trajs = trackMotion(samples, w, h);
    const corners = trajs.filter((tr) => tr.label !== 'centroid');
    expect(corners.length).toBeGreaterThanOrEqual(1);
    const totalDx = (11 * stepX) / w;
    for (const corner of corners) {
      const first = corner.points[0]!;
      const last = corner.points.at(-1)!;
      expect(Math.abs((last.x - first.x) - totalDx)).toBeLessThan(0.03);
    }
  });

  it('keeps formatted motionTiming output strictly within 2000 characters on 48 dense frames', () => {
    const w = 128;
    const h = 128;
    const samples: LumaSample[] = Array.from({ length: 48 }, (_, i) => {
      const luma = new Uint8Array(w * h).fill(240);
      const x = 18 + (i * 2) % 90;
      const y = 30 + ((i * 3) % 60);
      drawRect(luma, w, h, x, y, 8, 15);
      drawRect(luma, w, h, 110 - (i * 2) % 80, 90 - (i % 40), 6, 40);
      return { time: i / 12, luma };
    });
    const text = motionTiming(samples, w, h)!;
    expect(text).toContain('Trajectories (norm x,y):');
    expect(text.length).toBeLessThanOrEqual(2000);
    expect(formatTrajectories(trackMotion(samples, w, h), 10)).toBe('');
  });
});

it('tracks both held poses instead of treating the vacated position as foreground', () => {
  const side = 128;
  const samples = Array.from({ length: 12 }, (_, i) => {
    const luma = new Uint8Array(side * side).fill(245);
    drawRect(luma, side, side, i < 6 ? 24 : 104, 64, 5, 25);
    return { time: i / 12, luma };
  });
  const centroid = trackMotion(samples, side, side).find(({ label }) => label === 'centroid')!;
  expect(centroid.points.at(0)).toEqual({ t: 0, x: 24.5 / side, y: 64.5 / side });
  expect(centroid.points[5]?.x).toBe(24.5 / side);
  expect(centroid.points[6]?.x).toBe(104.5 / side);
  expect(centroid.points.at(-1)).toEqual({ t: 11 / 12, x: 104.5 / side, y: 64.5 / side });
});

it('resamples to keep all six summaries when the full sample density exceeds the text budget', () => {
  const tracks = Array.from({ length: 7 }, (_, i) => ({
    label: `point-${i}`,
    points: Array.from({ length: 12 }, (_, t) => ({ t, x: i / 10, y: t / 12 })),
  }));
  const formatted = formatTrajectories(tracks, 800);
  expect(formatted).toContain('point-5');
  expect(formatted).not.toContain('point-6');
  expect(formatted.length).toBeLessThanOrEqual(800);
});
