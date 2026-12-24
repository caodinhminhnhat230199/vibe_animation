import type { EffectStackItem } from './decode';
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

/** First and last column and row with any coverage; null for an empty layer. */
function alphaBounds(rgba: Uint8ClampedArray, width: number, height: number): [number, number, number, number] | null {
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
  return maxX < minX ? null : [minX, minY, maxX, maxY];
}

/** Matches the reference three-box filter, including zero padding and premultiplied math, over the tight active bounds. */
export function applyEffect(ctx: Ctx2D, { effect, sigma, tint }: LayerEffect): void {
  const { width, height } = ctx.canvas;
  const pixels = width * height;
  if (pixels === 0 || pixels > MAX_EFFECT_PIXELS || !Number.isFinite(sigma) || sigma <= 0) return;
  const image = ctx.getImageData(0, 0, width, height);
  const rgba = image.data;
  const bounds = alphaBounds(rgba, width, height);
  if (!bounds) return;
  const [minX, minY, maxX, maxY] = bounds;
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

const MAX_BLUR_SIGMA = 64;
const MAX_OFFSET = 512;
const MAX_SPREAD = 64;
const MAX_STACK = 8;

/** An effect's numbers inside the limits of `vbie-raster`, in whole pixels where it uses those. */
function effectNumbers(item: EffectStackItem) {
  const within = (value: number, low: number, high: number) => Number.isFinite(value) ? Math.max(low, Math.min(high, value)) : 0;
  return {
    sigma: within(item.sigma, 0, MAX_BLUR_SIGMA),
    ox: Math.round(within(item.offsetX, -MAX_OFFSET, MAX_OFFSET)),
    oy: Math.round(within(item.offsetY, -MAX_OFFSET, MAX_OFFSET)),
    spread: Math.round(within(item.spread, 0, MAX_SPREAD)),
  };
}

/** Whether `applyEffectStackGpu` can draw the stack. ponytail: spread needs a dilation, which `ctx.filter` lacks; those stay on the CPU. */
export function gpuStack(effects: readonly EffectStackItem[]): boolean {
  return effects.slice(0, MAX_STACK).every((item) => item.kind === 1 || item.kind === 5 || effectNumbers(item).spread === 0);
}

/** `applyEffectStack` with `ctx.filter` and compositing, without reading a pixel back: for playback at 60 fps. */
export function applyEffectStackGpu(ctx: Ctx2D, parent: Ctx2D | null, scratchA: Ctx2D, scratchB: Ctx2D, effects: readonly EffectStackItem[]): void {
  const { width, height } = ctx.canvas;
  if (width === 0 || height === 0) return;
  const blurred = (into: Ctx2D, from: Ctx2D, sigma: number) => {
    resetCtx(into, width, height);
    if (sigma > 0) into.filter = `blur(${sigma}px)`;
    into.drawImage(from.canvas, 0, 0);
    into.filter = 'none';
  };
  const compose = (operation: GlobalCompositeOperation, from: Ctx2D, alpha = 1) => {
    ctx.globalAlpha = alpha;
    ctx.globalCompositeOperation = operation;
    ctx.drawImage(from.canvas, 0, 0);
    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
  };
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  for (const item of effects.slice(0, MAX_STACK)) {
    const { sigma, ox, oy } = effectNumbers(item);
    const tint = `rgb(${(item.color >>> 16) & 255},${(item.color >>> 8) & 255},${item.color & 255})`;
    const tintAlpha = ((item.color >>> 24) & 255) / 255;
    if (item.kind === 1) {
      if (sigma === 0) continue;
      blurred(scratchA, ctx, sigma);
      ctx.clearRect(0, 0, width, height);
      compose('source-over', scratchA);
    } else if (item.kind === 2 || item.kind === 3) {
      // The layer's shape in the tint, blurred, behind the layer.
      resetCtx(scratchA, width, height);
      scratchA.drawImage(ctx.canvas, item.kind === 3 ? ox : 0, item.kind === 3 ? oy : 0);
      scratchA.globalCompositeOperation = 'source-in';
      scratchA.fillStyle = tint;
      scratchA.fillRect(0, 0, width, height);
      blurred(scratchB, scratchA, sigma);
      compose('destination-over', scratchB, tintAlpha);
    } else if (item.kind === 4) {
      // Everything outside the shape in the tint, blurred into it.
      resetCtx(scratchA, width, height);
      scratchA.fillStyle = tint;
      scratchA.fillRect(0, 0, width, height);
      scratchA.globalCompositeOperation = 'destination-out';
      scratchA.drawImage(ctx.canvas, ox, oy);
      blurred(scratchB, scratchA, sigma);
      compose('source-atop', scratchB, tintAlpha);
    } else if (item.kind === 5 && sigma > 0 && parent && parent.canvas.width === width && parent.canvas.height === height) {
      blurred(scratchA, parent, sigma);
      scratchA.globalCompositeOperation = 'destination-in';
      scratchA.drawImage(ctx.canvas, 0, 0);
      compose('destination-over', scratchA);
    }
  }
}

function dilateAlpha(alpha: Uint8Array, width: number, height: number, radius: number): void {
  const tmp = new Uint8Array(alpha.length);
  for (let y = 0; y < height; y++) {
    const row = y * width;
    for (let x = 0; x < width; x++) {
      const lo = Math.max(0, x - radius);
      const hi = Math.min(width, x + radius + 1);
      let m = 0;
      for (let xx = lo; xx < hi; xx++) {
        const v = alpha[row + xx];
        if (v > m) m = v;
      }
      tmp[row + x] = m;
    }
  }
  for (let x = 0; x < width; x++) {
    for (let y = 0; y < height; y++) {
      const lo = Math.max(0, y - radius);
      const hi = Math.min(height, y + radius + 1);
      let m = 0;
      for (let yy = lo; yy < hi; yy++) {
        const v = tmp[yy * width + x];
        if (v > m) m = v;
      }
      alpha[y * width + x] = m;
    }
  }
}

/** Applies an ordered v1.6 multi-effect stack using premultiplied RGBA math matching `vbie-raster`. */
export function applyEffectStack(ctx: Ctx2D, parent: Ctx2D | null, effects: readonly EffectStackItem[]): void {
  const { width: fullWidth, height: fullHeight } = ctx.canvas;
  if (fullWidth * fullHeight === 0 || fullWidth * fullHeight > MAX_EFFECT_PIXELS || effects.length === 0) return;
  const image = ctx.getImageData(0, 0, fullWidth, fullHeight);
  const rgba = image.data;
  const bounds = alphaBounds(rgba, fullWidth, fullHeight);
  if (!bounds) return;
  // Only as far around the drawing as the effects reach: beyond that nothing changes.
  const reach = effects.slice(0, MAX_STACK).reduce((sum, item) => {
    const { sigma, ox, oy, spread } = effectNumbers(item);
    return sum + Math.max(Math.abs(ox), Math.abs(oy)) + spread + (sigma > 0 ? boxWidths(sigma).reduce((all, box) => all + (box >> 1), 0) : 0);
  }, 0);
  const left = Math.max(0, bounds[0] - reach);
  const top = Math.max(0, bounds[1] - reach);
  const width = Math.min(fullWidth, bounds[2] + 1 + reach) - left;
  const height = Math.min(fullHeight, bounds[3] + 1 + reach) - top;
  const pixels = width * height;
  // Convert to premultiplied RGBA once across the stack for exact parity with vbie-raster.
  const pre = new Uint8Array(pixels * 4);
  /** Where pixel `i` of `pre` is in the whole layer. */
  const at = (i: number) => ((top + Math.floor(i / width)) * fullWidth + left + (i % width)) * 4;
  for (let i = 0; i < pixels; i++) {
    const from = at(i);
    const a = rgba[from + 3];
    for (let c = 0; c < 3; c++) pre[i * 4 + c] = round255(rgba[from + c] * a);
    pre[i * 4 + 3] = a;
  }

  for (let idx = 0; idx < Math.min(effects.length, MAX_STACK); idx++) {
    const item = effects[idx];
    const { sigma, ox, oy, spread } = effectNumbers(item);
    const tintA = (item.color >>> 24) & 255;
    const tintRgb = [(item.color >>> 16) & 255, (item.color >>> 8) & 255, item.color & 255];

    if (item.kind === 1) {
      if (sigma > 0) blurRegion(pre, width, height, 4, boxWidths(sigma));
    } else if (item.kind === 2 || item.kind === 3) {
      const dx = item.kind === 3 ? ox : 0;
      const dy = item.kind === 3 ? oy : 0;
      const alpha = new Uint8Array(pixels);
      for (let y = 0; y < height; y++) {
        const sy = y - dy;
        if (sy < 0 || sy >= height) continue;
        const srow = sy * width;
        const drow = y * width;
        for (let x = 0; x < width; x++) {
          const sx = x - dx;
          if (sx >= 0 && sx < width) alpha[drow + x] = pre[(srow + sx) * 4 + 3];
        }
      }
      if (spread > 0) dilateAlpha(alpha, width, height, spread);
      if (sigma > 0) blurRegion(alpha, width, height, 1, boxWidths(sigma));
      for (let i = 0; i < pixels; i++) {
        const effA = round255(alpha[i] * tintA);
        if (effA === 0) continue;
        const pi = i * 4;
        const behind = 255 - pre[pi + 3];
        for (let c = 0; c < 3; c++) {
          pre[pi + c] = Math.min(255, pre[pi + c] + round255(round255(effA * tintRgb[c]) * behind));
        }
        pre[pi + 3] = Math.min(255, pre[pi + 3] + round255(effA * behind));
      }
    } else if (item.kind === 4) {
      const inv = new Uint8Array(pixels);
      inv.fill(255);
      for (let y = 0; y < height; y++) {
        const sy = y - oy;
        if (sy < 0 || sy >= height) continue;
        const srow = sy * width;
        const drow = y * width;
        for (let x = 0; x < width; x++) {
          const sx = x - ox;
          if (sx >= 0 && sx < width) inv[drow + x] = 255 - pre[(srow + sx) * 4 + 3];
        }
      }
      if (spread > 0) dilateAlpha(inv, width, height, spread);
      if (sigma > 0) blurRegion(inv, width, height, 1, boxWidths(sigma));
      for (let i = 0; i < pixels; i++) {
        const pi = i * 4;
        const dstA = pre[pi + 3];
        const ia = inv[i];
        if (dstA === 0 || ia === 0) continue;
        const sa = round255(round255(ia * tintA) * dstA);
        const invSa = 255 - sa;
        for (let c = 0; c < 3; c++) {
          pre[pi + c] = Math.min(255, round255(sa * tintRgb[c]) + round255(pre[pi + c] * invSa));
        }
      }
    } else if (item.kind === 5 && sigma > 0 && parent && parent.canvas.width === fullWidth && parent.canvas.height === fullHeight) {
      const bgImg = parent.getImageData(left, top, width, height);
      const bgData = bgImg.data;
      const bg = new Uint8Array(bgData.length);
      for (let i = 0; i < bgData.length; i += 4) {
        const a = bgData[i + 3];
        bg[i] = round255(bgData[i] * a);
        bg[i + 1] = round255(bgData[i + 1] * a);
        bg[i + 2] = round255(bgData[i + 2] * a);
        bg[i + 3] = a;
      }
      blurRegion(bg, width, height, 4, boxWidths(sigma));
      for (let i = 0; i < pixels; i++) {
        const pi = i * 4;
        const srcA = pre[pi + 3];
        if (srcA === 0) continue;
        const invA = 255 - srcA;
        for (let c = 0; c < 4; c++) {
          const maskedBg = round255(bg[pi + c] * srcA);
          pre[pi + c] = Math.min(255, pre[pi + c] + round255(maskedBg * invA));
        }
      }
    }
  }

  for (let i = 0; i < pixels; i++) {
    const to = at(i);
    const a = pre[i * 4 + 3];
    for (let c = 0; c < 3; c++) rgba[to + c] = a > 0 ? Math.min(255, Math.round(pre[i * 4 + c] * 255 / a)) : 0;
    rgba[to + 3] = a;
  }
  ctx.putImageData(image, 0, 0);
}
