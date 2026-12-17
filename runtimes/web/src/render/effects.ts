import type { Ctx2D } from './replay';

export interface LayerEffect {
  effect: 1 | 2;
  sigma: number;
  tint: number;
}

const MAX_EFFECT_PIXELS = 4 * 1024 * 1024;
const round255 = (value: number) => Math.floor((value + 127) / 255);

function boxWidths(sigma: number): number[] {
  const ideal = Math.floor(Math.sqrt(4 * sigma * sigma + 1));
  const lower = ideal % 2 === 0 ? ideal - 1 : ideal;
  const lowerPasses = Math.round((12 * sigma * sigma - 3 * lower * lower - 12 * lower - 9) / (-4 * lower - 4));
  return Array.from({ length: 3 }, (_, index) => index < lowerPasses ? lower : lower + 2);
}

/** Sliding sum over each line. Samples outside the viewport have zero coverage. */
function boxPass(src: Uint8Array, dst: Uint8Array, lines: number, length: number,
  lineStride: number, step: number, channels: number, width: number): void {
  const radius = width >> 1;
  for (let line = 0; line < lines; line++) {
    for (let channel = 0; channel < channels; channel++) {
      const start = line * lineStride + channel;
      let total = 0;
      for (let pos = 0; pos < Math.min(radius, length); pos++) total += src[start + pos * step];
      for (let pos = 0; pos < length; pos++) {
        if (pos + radius < length) total += src[start + (pos + radius) * step];
        dst[start + pos * step] = Math.floor((total + radius) / width);
        if (pos >= radius) total -= src[start + (pos - radius) * step];
      }
    }
  }
}

function resetCtx(ctx: Ctx2D, width: number, height: number): void {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = 'source-over';
  if ('filter' in ctx) ctx.filter = 'none';
  ctx.clearRect(0, 0, width, height);
}

function blurRegion(data: Uint8Array, width: number, height: number, channels: number, boxes: number[]): void {
  const buffer = new Uint8Array(data.length);
  for (const box of boxes) {
    if (box <= 1) continue;
    boxPass(data, buffer, height, width, width * channels, channels, channels, box);
    boxPass(buffer, data, width, height, channels, width * channels, channels, box);
  }
}

/** GPU-accelerated Canvas2D approximation using `ctx.filter = blur(...)` for 60fps browser playback. */
export function applyEffectGpu(ctx: Ctx2D, scratchA: Ctx2D, scratchB: Ctx2D, { effect, sigma, tint }: LayerEffect): void {
  const { width, height } = ctx.canvas;
  if (width === 0 || height === 0 || !Number.isFinite(sigma) || sigma <= 0 || !('filter' in scratchA)) return;
  const clamped = Math.min(sigma, 32);
  if (effect === 1) {
    resetCtx(scratchA, width, height);
    scratchA.filter = `blur(${clamped}px)`;
    scratchA.drawImage(ctx.canvas, 0, 0);
    scratchA.filter = 'none';
    resetCtx(ctx, width, height);
    ctx.drawImage(scratchA.canvas, 0, 0);
    return;
  }
  const tintAlpha = (tint >>> 24) / 255;
  if (tintAlpha <= 0 || !('filter' in scratchB)) return;
  resetCtx(scratchA, width, height);
  scratchA.drawImage(ctx.canvas, 0, 0);
  scratchA.globalCompositeOperation = 'source-in';
  scratchA.fillStyle = `rgb(${(tint >>> 16) & 255},${(tint >>> 8) & 255},${tint & 255})`;
  scratchA.fillRect(0, 0, width, height);
  scratchA.globalCompositeOperation = 'source-over';
  resetCtx(scratchB, width, height);
  scratchB.globalAlpha = tintAlpha;
  scratchB.filter = `blur(${clamped}px)`;
  scratchB.drawImage(scratchA.canvas, 0, 0);
  scratchB.filter = 'none';
  scratchB.globalAlpha = 1;
  scratchB.drawImage(ctx.canvas, 0, 0);
  resetCtx(ctx, width, height);
  ctx.drawImage(scratchB.canvas, 0, 0);
}

/** Matches the reference three-box filter, including zero padding and premultiplied math, over the tight active bounds. */
export function applyEffect(ctx: Ctx2D, { effect, sigma, tint }: LayerEffect): void {
  const { width, height } = ctx.canvas;
  const pixels = width * height;
  if (pixels === 0 || pixels > MAX_EFFECT_PIXELS || !Number.isFinite(sigma) || sigma <= 0) return;
  const image = ctx.getImageData(0, 0, width, height);
  const rgba = image.data;
  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < height; y++) {
    const row = y * width;
    for (let x = 0; x < width; x++) {
      if (rgba[(row + x) * 4 + 3] === 0) continue;
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
    }
  }
  if (maxX < minX) return;
  const boxes = boxWidths(Math.min(sigma, 32));
  const pad = boxes.reduce((sum, box) => sum + (box >> 1), 0);
  const x0 = Math.max(0, minX - pad);
  const y0 = Math.max(0, minY - pad);
  const x1 = Math.min(width, maxX + 1 + pad);
  const y1 = Math.min(height, maxY + 1 + pad);
  const cw = x1 - x0;
  const ch = y1 - y0;
  const channels = effect === 1 ? 4 : 1;
  const plane = new Uint8Array(cw * ch * channels);
  for (let y = 0; y < ch; y++) {
    const srcRow = (y0 + y) * width + x0;
    const dstRow = y * cw;
    for (let x = 0; x < cw; x++) {
      const si = (srcRow + x) * 4;
      const a = rgba[si + 3];
      if (effect === 1) {
        const di = (dstRow + x) * 4;
        for (let c = 0; c < 3; c++) plane[di + c] = round255(rgba[si + c] * a);
        plane[di + 3] = a;
      } else {
        plane[dstRow + x] = a;
      }
    }
  }
  blurRegion(plane, cw, ch, channels, boxes);
  const tintAlpha = tint >>> 24;
  const tintRgb = [(tint >>> 16) & 255, (tint >>> 8) & 255, tint & 255];
  for (let y = 0; y < ch; y++) {
    const srcRow = (y0 + y) * width + x0;
    const dstRow = y * cw;
    for (let x = 0; x < cw; x++) {
      const si = (srcRow + x) * 4;
      const pIdx = dstRow + x;
      const pAt = pIdx * 4;
      const srcA = rgba[si + 3];
      const glowA = effect === 2 ? round255(plane[pIdx] * tintAlpha) : 0;
      const transparent = 255 - srcA;
      const alpha = effect === 1 ? plane[pAt + 3] : srcA + round255(glowA * transparent);
      for (let c = 0; c < 3; c++) {
        const premul = effect === 1 ? plane[pAt + c]
          : round255(rgba[si + c] * srcA) + round255(round255(glowA * tintRgb[c]) * transparent);
        rgba[si + c] = alpha > 0 ? Math.round(premul * 255 / alpha) : 0;
      }
      rgba[si + 3] = alpha;
    }
  }
  ctx.putImageData(image, 0, 0);
}
