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

function blur(data: Uint8Array, width: number, height: number, channels: number, sigma: number): void {
  const buffer = new Uint8Array(data.length);
  for (const box of boxWidths(sigma)) {
    if (box <= 1) continue;
    boxPass(data, buffer, height, width, width * channels, channels, channels, box);
    boxPass(buffer, data, width, height, channels, width * channels, channels, box);
  }
}

/** Matches the reference three-box filter, including zero padding and premultiplied math. */
export function applyEffect(ctx: Ctx2D, { effect, sigma, tint }: LayerEffect): void {
  const { width, height } = ctx.canvas;
  const pixels = width * height;
  if (pixels === 0 || pixels > MAX_EFFECT_PIXELS || !Number.isFinite(sigma) || sigma <= 0) return;
  const image = ctx.getImageData(0, 0, width, height);
  const rgba = image.data;
  const channels = effect === 1 ? 4 : 1;
  const plane = new Uint8Array(pixels * channels);
  for (let i = 0; i < pixels; i++) {
    const at = i * 4;
    const a = rgba[at + 3];
    if (effect === 1) {
      for (let c = 0; c < 3; c++) plane[at + c] = round255(rgba[at + c] * a);
      plane[at + 3] = a;
    } else plane[i] = a;
  }
  blur(plane, width, height, channels, Math.min(sigma, 32));
  const tintAlpha = tint >>> 24;
  const tintRgb = [(tint >>> 16) & 255, (tint >>> 8) & 255, tint & 255];
  for (let i = 0; i < pixels; i++) {
    const at = i * 4;
    const srcA = rgba[at + 3];
    const glowA = effect === 2 ? round255(plane[i] * tintAlpha) : 0;
    const transparent = 255 - srcA;
    const alpha = effect === 1 ? plane[at + 3] : srcA + round255(glowA * transparent);
    for (let c = 0; c < 3; c++) {
      const premul = effect === 1 ? plane[at + c]
        : round255(rgba[at + c] * srcA) + round255(round255(glowA * tintRgb[c]) * transparent);
      rgba[at + c] = alpha > 0 ? Math.round(premul * 255 / alpha) : 0;
    }
    rgba[at + 3] = alpha;
  }
  ctx.putImageData(image, 0, 0);
}
