import type { EffectStackItem } from './decode';
import type { Ctx2D } from './replay';
import type { LayerEffect } from './effects';

export type EntryKind = 'save' | 'layer' | 'maskPhase' | 'maskContent' | 'cappedMaskBegin' | 'cappedMaskContent';

/** Unified stack for SAVE, LAYER_BEGIN, and MASK_* blocks. */
export interface Entry {
  kind: EntryKind;
  ctx: Ctx2D;
  parent?: Ctx2D;
  opacity?: number;
  blend?: GlobalCompositeOperation;
  effect?: LayerEffect;
  effectStack?: EffectStackItem[];
  cacheKey?: string;
  maskCtx?: Ctx2D;
  contentCtx?: Ctx2D;
  luminance?: boolean;
  inverted?: boolean;
  transform?: DOMMatrix;
}

/** Finds the innermost open mask entry on `stack` across intermediate SAVE/LAYER frames. */
export function findMaskEntry(stack: Entry[], allowContent: boolean): number {
  for (let k = stack.length - 1; k >= 0; k--) {
    const kind = stack[k].kind;
    if (kind === 'save' || kind === 'layer') continue;
    if (kind === 'maskPhase' || kind === 'cappedMaskBegin') return k;
    if (allowContent && (kind === 'maskContent' || kind === 'cappedMaskContent')) return k;
    return -1;
  }
  return -1;
}

/** Resets a pooled offscreen layer to clean identity transform, clears pixels, and sets `t`. */
export function prepareLayer(layer: Ctx2D, t: DOMMatrix): void {
  layer.setTransform(1, 0, 0, 1, 0, 0);
  layer.clearRect(0, 0, layer.canvas.width, layer.canvas.height);
  layer.save();
  layer.setTransform(t);
}

/** Converts mask RGB+alpha in-place into Rec.709 premultiplied luminance alpha coverage. */
export function applyLuminance(ctx: Ctx2D): void {
  const { width, height } = ctx.canvas;
  if (width === 0 || height === 0) return;
  const img = ctx.getImageData(0, 0, width, height) as ImageData | undefined;
  if (!img) return;
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    d[i + 3] = Math.round((0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]) * (d[i + 3] / 255));
  }
  ctx.putImageData(img, 0, 0);
}

/** Masks `content` by `mask` (`destination-in` or `-out`) and draws onto `parent` with outer clip intact. */
export function compositeMasked(parent: Ctx2D, content: Ctx2D, mask: Ctx2D, inverted: boolean): void {
  if (mask.canvas.width > 0 && mask.canvas.height > 0) {
    content.save();
    try {
      content.setTransform(1, 0, 0, 1, 0, 0);
      content.globalAlpha = 1;
      content.globalCompositeOperation = inverted ? 'destination-out' : 'destination-in';
      content.drawImage(mask.canvas, 0, 0);
    } finally {
      content.restore();
    }
  }
  if (content.canvas.width > 0 && content.canvas.height > 0) {
    parent.save();
    try {
      parent.setTransform(1, 0, 0, 1, 0, 0);
      parent.globalAlpha = 1;
      parent.globalCompositeOperation = 'source-over';
      parent.drawImage(content.canvas, 0, 0);
    } finally {
      parent.restore();
    }
  }
}
