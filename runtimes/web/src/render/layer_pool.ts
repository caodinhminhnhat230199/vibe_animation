import type { Ctx2D } from './replay';

const IDLE_SHRINK_FRAMES = 60;

/** Zero-allocates a canvas backing store when dropped from the pool so GPU memory is released promptly. */
function releaseCanvas(ctx: Ctx2D | undefined): void {
  if (!ctx) return;
  try {
    ctx.canvas.width = 0;
    ctx.canvas.height = 0;
  } catch {
    // Mocked test contexts may expose read-only canvas dimensions.
  }
}

/**
 * Reusable offscreen Canvas2D layer and effect-scratch pool that shrinks tail capacity
 * after `shrinkAfter` consecutive low-water frames.
 */
export class LayerPool {
  private layers: Ctx2D[] = [];
  private scratches: Ctx2D[] = [];
  private peakDepth = 0;
  private usedScratch = false;
  private layerIdleFrames = 0;
  private scratchIdleFrames = 0;

  constructor(private shrinkAfter = IDLE_SHRINK_FRAMES) {}

  beginFrame(): void {
    this.peakDepth = 0;
    this.usedScratch = false;
  }

  getLayer(depth: number, w: number, h: number, createLayer: (w: number, h: number) => Ctx2D): Ctx2D | null {
    if (w === 0 || h === 0) return null; // drawImage of an empty canvas throws
    if (depth + 1 > this.peakDepth) this.peakDepth = depth + 1;
    const held = this.layers[depth];
    if (held && held.canvas.width === w && held.canvas.height === h) return held;
    try {
      releaseCanvas(held);
      return (this.layers[depth] = createLayer(w, h));
    } catch {
      return null;
    }
  }

  getScratch(index: number, w: number, h: number, createLayer: (w: number, h: number) => Ctx2D): Ctx2D | null {
    if (w === 0 || h === 0) return null;
    this.usedScratch = true;
    const held = this.scratches[index];
    if (held && held.canvas.width === w && held.canvas.height === h) return held;
    try {
      releaseCanvas(held);
      return (this.scratches[index] = createLayer(w, h));
    } catch {
      return null;
    }
  }

  endFrame(): void {
    if (this.layers.length > this.peakDepth) {
      if (++this.layerIdleFrames >= this.shrinkAfter) {
        for (let i = this.peakDepth; i < this.layers.length; i++) releaseCanvas(this.layers[i]);
        this.layers.length = this.peakDepth;
        this.layerIdleFrames = 0;
      }
    } else {
      this.layerIdleFrames = 0;
    }

    if (this.scratches.length > 0 && !this.usedScratch) {
      if (++this.scratchIdleFrames >= this.shrinkAfter) {
        for (const s of this.scratches) releaseCanvas(s);
        this.scratches.length = 0;
        this.scratchIdleFrames = 0;
      }
    } else {
      this.scratchIdleFrames = 0;
    }
  }

  clear(): void {
    for (const l of this.layers) releaseCanvas(l);
    for (const s of this.scratches) releaseCanvas(s);
    this.layers = [];
    this.scratches = [];
    this.peakDepth = 0;
    this.usedScratch = false;
    this.layerIdleFrames = 0;
    this.scratchIdleFrames = 0;
  }

  /** Current pooled layer count (exposed for diagnostics and tests). */
  get layerCount(): number {
    return this.layers.length;
  }

  get scratchCount(): number {
    return this.scratches.length;
  }
}
