import type { Command, EffectStackItem, Paint } from './decode';
import type { Ctx2D } from './replay';

export const DEFAULT_EFFECT_CACHE_BYTES = 64 * 1024 * 1024;

function releaseCanvas(ctx: Ctx2D | undefined): void {
  if (!ctx) return;
  try {
    ctx.canvas.width = 0;
    ctx.canvas.height = 0;
  } catch {
    // Mocked test contexts may expose read-only canvas dimensions.
  }
}

function normNum(n: number): number {
  return Object.is(n, -0) ? 0 : n;
}

function serializePaint(paint: Paint, parts: string[]): void {
  parts.push(paint.kind);
  if (paint.kind === 'solid') {
    parts.push(String(paint.argb));
    return;
  }
  if (paint.kind === 'linear') {
    parts.push(
      String(normNum(paint.x0)),
      String(normNum(paint.y0)),
      String(normNum(paint.x1)),
      String(normNum(paint.y1)),
    );
  } else {
    parts.push(String(normNum(paint.cx)), String(normNum(paint.cy)), String(normNum(paint.radius)));
  }
  parts.push(String(paint.stops.length));
  for (const s of paint.stops) {
    parts.push(String(normNum(s.position)), String(s.argb));
  }
}

export interface EffectCacheContext {
  width: number;
  height: number;
  gpuEffects: boolean;
  matrix: [number, number, number, number, number, number];
  root: Extract<Command, { op: 'effectBegin' | 'effectStackBegin' }>;
  cmds: Command[];
  startIndex: number;
  getPathVersion(id: number): number;
  getImageVersion(id: number): number;
  hasDecodedImage(id: number): boolean;
}

export interface ScannedEffectSubtree {
  endIndex: number;
  cacheable: boolean;
  key: string | null;
}

function hasBackgroundBlur(effects: EffectStackItem[]): boolean {
  for (const eff of effects) {
    if (eff.kind === 5) return true;
  }
  return false;
}

/**
 * Finds the matching `layerEnd` for an `effectBegin`/`effectStackBegin` command and
 * builds a deterministic cache key when the subtree is pure and cache-eligible.
 */
export function scanEffectSubtree(input: EffectCacheContext): ScannedEffectSubtree {
  const { cmds, startIndex, root } = input;
  if (input.width <= 0 || input.height <= 0) {
    return { endIndex: -1, cacheable: false, key: null };
  }
  const rootHasBackdrop = root.op === 'effectStackBegin' && hasBackgroundBlur(root.effects);
  let openDepth = 1;
  let endIndex = -1;
  let cacheable = !rootHasBackdrop;

  for (let i = startIndex + 1; i < cmds.length; i++) {
    const c = cmds[i];
    switch (c.op) {
      case 'save':
      case 'layerBegin':
      case 'effectBegin':
        openDepth++;
        break;
      case 'effectStackBegin':
        openDepth++;
        if (hasBackgroundBlur(c.effects)) cacheable = false;
        break;
      case 'restore':
      case 'layerEnd':
        openDepth--;
        if (openDepth === 0) {
          endIndex = i;
        }
        break;
      case 'definePath':
      case 'updatePath':
      case 'freePath':
      case 'defineImage':
        cacheable = false;
        break;
      case 'image':
        if (!input.hasDecodedImage(c.id)) cacheable = false;
        break;
    }
    if (endIndex !== -1) break;
  }

  if (endIndex === -1 || !cacheable) {
    return { endIndex, cacheable: false, key: null };
  }

  const parts: string[] = [
    `${input.width}x${input.height}`,
    input.gpuEffects ? 'g1' : 'g0',
    input.matrix.map((n) => String(normNum(n))).join(','),
  ];

  if (root.op === 'effectBegin') {
    parts.push('E1', String(root.effect), String(normNum(root.sigma)), String(root.tint));
  } else {
    parts.push('ES', String(root.effects.length));
    for (const eff of root.effects) {
      parts.push(
        String(eff.kind),
        String(normNum(eff.sigma)),
        String(normNum(eff.offsetX)),
        String(normNum(eff.offsetY)),
        String(normNum(eff.spread)),
        String(eff.color),
      );
    }
  }

  for (let i = startIndex + 1; i < endIndex; i++) {
    const c = cmds[i];
    parts.push(c.op);
    switch (c.op) {
      case 'transform':
        parts.push(c.m.map((n) => String(normNum(n))).join(','));
        break;
      case 'clipPath':
        parts.push(
          String(c.pathId),
          String(input.getPathVersion(c.pathId)),
          String(c.rule),
          c.m.map((n) => String(normNum(n))).join(','),
        );
        break;
      case 'fill':
        parts.push(String(c.pathId), String(input.getPathVersion(c.pathId)), String(c.rule));
        serializePaint(c.paint, parts);
        break;
      case 'stroke':
        parts.push(
          String(c.pathId),
          String(input.getPathVersion(c.pathId)),
          String(normNum(c.thickness)),
          String(c.cap),
          String(c.join),
          String(normNum(c.miterLimit)),
        );
        serializePaint(c.paint, parts);
        break;
      case 'layerBegin':
        parts.push(String(normNum(c.opacity)), String(c.blend));
        break;
      case 'effectBegin':
        parts.push(
          String(normNum(c.opacity)),
          String(c.blend),
          String(c.effect),
          String(normNum(c.sigma)),
          String(c.tint),
        );
        break;
      case 'effectStackBegin':
        parts.push(String(normNum(c.opacity)), String(c.blend), String(c.effects.length));
        for (const eff of c.effects) {
          parts.push(
            String(eff.kind),
            String(normNum(eff.sigma)),
            String(normNum(eff.offsetX)),
            String(normNum(eff.offsetY)),
            String(normNum(eff.spread)),
            String(eff.color),
          );
        }
        break;
      case 'image':
        parts.push(
          String(c.id),
          String(input.getImageVersion(c.id)),
          String(normNum(c.x)),
          String(normNum(c.y)),
          String(normNum(c.width)),
          String(normNum(c.height)),
          String(normNum(c.opacity)),
        );
        break;
      case 'maskBegin':
        parts.push(String(c.mode));
        break;
      case 'save':
      case 'restore':
      case 'layerEnd':
      case 'maskContent':
      case 'maskEnd':
        break;
    }
  }

  return { endIndex, cacheable: true, key: parts.join('|') };
}

interface CacheEntry {
  ctx: Ctx2D;
  bytes: number;
}

/**
 * Bounded LRU bitmap cache for filtered offscreen effect layers (max 64 MiB by default).
 */
export class EffectCache {
  private entries = new Map<string, CacheEntry>();
  private totalBytes = 0;
  private hitCount = 0;
  private missCount = 0;

  constructor(readonly maxBytes = DEFAULT_EFFECT_CACHE_BYTES) {}

  get size(): number {
    return this.entries.size;
  }

  get byteSize(): number {
    return this.totalBytes;
  }

  get hits(): number {
    return this.hitCount;
  }

  get misses(): number {
    return this.missCount;
  }

  get(key: string): Ctx2D | null {
    const found = this.entries.get(key);
    if (!found) {
      this.missCount++;
      return null;
    }
    this.entries.delete(key);
    this.entries.set(key, found);
    this.hitCount++;
    return found.ctx;
  }

  set(
    key: string,
    w: number,
    h: number,
    source: Ctx2D,
    createLayer: (width: number, height: number) => Ctx2D,
  ): boolean {
    const bytes = w * h * 4;
    if (w <= 0 || h <= 0 || !Number.isFinite(bytes) || bytes > this.maxBytes) {
      return false;
    }

    let copy: Ctx2D;
    try {
      copy = createLayer(w, h);
    } catch {
      return false;
    }

    try {
      copy.save();
      try {
        copy.setTransform(1, 0, 0, 1, 0, 0);
        copy.globalAlpha = 1;
        copy.globalCompositeOperation = 'source-over';
        copy.clearRect(0, 0, w, h);
        copy.drawImage(source.canvas, 0, 0);
      } finally {
        copy.restore();
      }
    } catch {
      releaseCanvas(copy);
      return false;
    }

    const existing = this.entries.get(key);
    if (existing) {
      this.entries.delete(key);
      this.totalBytes -= existing.bytes;
      releaseCanvas(existing.ctx);
    }

    this.entries.set(key, { ctx: copy, bytes });
    this.totalBytes += bytes;

    while (this.totalBytes > this.maxBytes && this.entries.size > 0) {
      const oldest = this.entries.entries().next().value;
      if (!oldest) break;
      const [oldKey, oldEntry] = oldest;
      this.entries.delete(oldKey);
      this.totalBytes -= oldEntry.bytes;
      releaseCanvas(oldEntry.ctx);
    }
    return true;
  }

  clear(): void {
    for (const entry of this.entries.values()) {
      releaseCanvas(entry.ctx);
    }
    this.entries.clear();
    this.totalBytes = 0;
    this.hitCount = 0;
    this.missCount = 0;
  }
}
