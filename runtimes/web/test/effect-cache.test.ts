import { createCanvas, Path2D as CanvasPath2D } from '@napi-rs/canvas';
import { describe, expect, it, vi } from 'vitest';
import type { Command } from '../src/render/decode';
import { Replayer, type Ctx2D } from '../src/render/replay';

const rectPath = (id: number, x = 8, y = 8, w = 16, h = 16): Command => ({
  op: 'definePath',
  id,
  verbs: Uint8Array.of(0, 1, 1, 1, 3),
  points: Float32Array.of(x, y, x + w, y, x + w, y + h, x, y + h),
});

describe('EffectCache in Replayer', () => {
  it('caches static effect layers across frames and skips recomputing blur', () => {
    vi.stubGlobal('Path2D', CanvasPath2D);
    try {
      let blurReads = 0;
      const replayer = new Replayer({
        createLayer: (width, height) => {
          const ctx = createCanvas(width, height).getContext('2d') as unknown as Ctx2D & {
            getImageData: (...args: unknown[]) => ImageData;
          };
          const orig = ctx.getImageData.bind(ctx);
          ctx.getImageData = (...args: unknown[]) => {
            blurReads++;
            return orig(...args);
          };
          return ctx;
        },
        decodeImage: () => Promise.reject(new Error('unexpected image')),
      });

      const cmds: Command[] = [
        rectPath(1),
        {
          op: 'effectStackBegin',
          opacity: 1,
          blend: 0,
          effects: [{ kind: 2, sigma: 3, offsetX: 0, offsetY: 0, spread: 0, color: 0xff00ff00 }],
        },
        { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
        { op: 'layerEnd' },
      ];

      const ctx1 = createCanvas(32, 32).getContext('2d');
      replayer.replay(ctx1 as unknown as Ctx2D, cmds);
      expect(blurReads).toBe(1);
      expect(replayer.effectCacheStats).toMatchObject({ hits: 0, misses: 1, size: 1, byteSize: 32 * 32 * 4 });

      const ctx2 = createCanvas(32, 32).getContext('2d');
      replayer.replay(ctx2 as unknown as Ctx2D, cmds);
      expect(blurReads).toBe(1);
      expect(replayer.effectCacheStats).toMatchObject({ hits: 1, misses: 1, size: 1 });

      const px1 = Array.from(ctx1.getImageData(0, 0, 32, 32).data);
      const px2 = Array.from(ctx2.getImageData(0, 0, 32, 32).data);
      expect(px2).toEqual(px1);

      replayer.clear();
      expect(replayer.effectCacheStats).toEqual({ hits: 0, misses: 0, size: 0, byteSize: 0 });
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('invalidates cached effect layer when path geometry, transform, or effect params change', () => {
    vi.stubGlobal('Path2D', CanvasPath2D);
    try {
      const replayer = new Replayer({
        createLayer: (width, height) => createCanvas(width, height).getContext('2d') as unknown as Ctx2D,
        decodeImage: () => Promise.reject(new Error('unexpected image')),
      });

      const base = (sigma: number): Command[] => [
        rectPath(1, 8, 8, 12, 12),
        { op: 'effectBegin', opacity: 1, blend: 0, effect: 1, sigma, tint: 0 },
        { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
        { op: 'layerEnd' },
      ];

      const canvas = createCanvas(32, 32).getContext('2d');
      replayer.replay(canvas as unknown as Ctx2D, base(2));
      expect(replayer.effectCacheStats.misses).toBe(1);

      replayer.replay(canvas as unknown as Ctx2D, base(4));
      expect(replayer.effectCacheStats.misses).toBe(2);

      // Geometry mutation via updatePath misses cache and updates output pixels.
      replayer.replay(canvas as unknown as Ctx2D, [
        {
          op: 'updatePath',
          id: 1,
          verbs: Uint8Array.of(0, 1, 1, 1, 3),
          points: Float32Array.of(20, 20, 28, 20, 28, 28, 20, 28),
        },
        { op: 'effectBegin', opacity: 1, blend: 0, effect: 1, sigma: 2, tint: 0 },
        { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
        { op: 'layerEnd' },
      ]);
      expect(replayer.effectCacheStats.misses).toBe(3);
      const movedPx = Array.from(canvas.getImageData(24, 24, 1, 1).data);
      expect(movedPx[3]).toBeGreaterThan(0);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('bypasses effect cache when BackgroundBlur is present in stack', () => {
    vi.stubGlobal('Path2D', CanvasPath2D);
    try {
      const replayer = new Replayer({
        createLayer: (width, height) => createCanvas(width, height).getContext('2d') as unknown as Ctx2D,
        decodeImage: () => Promise.reject(new Error('unexpected image')),
      });

      const runWithBg = (bgColor: number) => {
        const canvas = createCanvas(32, 32).getContext('2d');
        replayer.replay(canvas as unknown as Ctx2D, [
          rectPath(1, 0, 0, 32, 32),
          rectPath(2, 8, 8, 16, 16),
          { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: bgColor } },
          {
            op: 'effectStackBegin',
            opacity: 1,
            blend: 0,
            effects: [{ kind: 5, sigma: 2, offsetX: 0, offsetY: 0, spread: 0, color: 0 }],
          },
          { op: 'fill', pathId: 2, rule: 0, paint: { kind: 'solid', argb: 0x80ffffff } },
          { op: 'layerEnd' },
        ]);
        return Array.from(canvas.getImageData(16, 16, 1, 1).data);
      };

      const redBg = runWithBg(0xffff0000);
      const blueBg = runWithBg(0xff0000ff);
      expect(replayer.effectCacheStats).toEqual({ hits: 0, misses: 0, size: 0, byteSize: 0 });
      expect(redBg[0]).toBeGreaterThan(redBg[2]);
      expect(blueBg[2]).toBeGreaterThan(blueBg[0]);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('evicts least-recently-used cached effect bitmaps under tight byte budget', () => {
    vi.stubGlobal('Path2D', CanvasPath2D);
    try {
      const oneLayerBytes = 16 * 16 * 4;
      const replayer = new Replayer(
        {
          createLayer: (width, height) => createCanvas(width, height).getContext('2d') as unknown as Ctx2D,
          decodeImage: () => Promise.reject(new Error('unexpected image')),
        },
        undefined,
        oneLayerBytes * 2,
      );
      const canvas = createCanvas(16, 16).getContext('2d');
      const runSigma = (sigma: number) =>
        replayer.replay(canvas as unknown as Ctx2D, [
          rectPath(1, 4, 4, 8, 8),
          { op: 'effectBegin', opacity: 1, blend: 0, effect: 1, sigma, tint: 0 },
          { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
          { op: 'layerEnd' },
        ]);

      runSigma(1);
      runSigma(2);
      runSigma(1); // touch 1 so 2 becomes LRU
      runSigma(3); // evicts 2, keeps 1 and 3

      expect(replayer.effectCacheStats).toMatchObject({ size: 2, byteSize: oneLayerBytes * 2 });
      const hitsBefore = replayer.effectCacheStats.hits;
      runSigma(1);
      expect(replayer.effectCacheStats.hits).toBe(hitsBefore + 1);
      runSigma(2);
      expect(replayer.effectCacheStats.misses).toBeGreaterThanOrEqual(4);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
