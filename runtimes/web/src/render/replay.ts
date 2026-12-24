import type { Command, Paint, Stop } from './decode';
import { ImageMipmaps, imageSize, projectedPixelScale } from './image-mips';
import { EffectCache, DEFAULT_EFFECT_CACHE_BYTES, scanEffectSubtree } from './effect_cache';
import { applyEffect, applyEffectGpu, applyEffectStack, applyEffectStackGpu, gpuStack } from './effects';
import { LayerPool } from './layer_pool';
import { applyLuminance, compositeMasked, type Entry, findMaskEntry, prepareLayer } from './mask';

export type Ctx2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

export interface ReplayHost {
  /** A transparent 2D context of this pixel size, used for LAYER_BEGIN. */
  createLayer(width: number, height: number): Ctx2D;
  decodeImage(bytes: Uint8Array, mime: 'png' | 'jpeg'): Promise<CanvasImageSource>;
  /** Use Canvas2D GPU filter for blur/glow instead of CPU three-box convolution. */
  gpuEffects?: boolean;
}

/** Open layers beyond this make LAYER_BEGIN act as SAVE (ADR-0004). */
const MAX_LAYER_DEPTH = 32;
/** tiny-skia / Skia degenerate-gradient threshold. */
const DEGENERATE = 1 / 32768;
const BLEND: GlobalCompositeOperation[] = [
  'source-over',
  'multiply',
  'screen',
  'overlay',
  'darken',
  'lighten',
  'color-dodge',
  'color-burn',
  'hard-light',
  'soft-light',
  'difference',
  'exclusion',
];
const CAP: CanvasLineCap[] = ['butt', 'round', 'square'];
const JOIN: CanvasLineJoin[] = ['miter', 'round', 'bevel'];
const MIME = ['png', 'jpeg'] as const;
/** The draws a one-draw layer collapses around (ADR-0004 layer collapse). */
const DRAWS = new Set<Command['op']>(['fill', 'stroke', 'image']);

const rgba = (argb: number) =>
  `rgba(${(argb >>> 16) & 255},${(argb >>> 8) & 255},${argb & 255},${((argb >>> 24) & 255) / 255})`;
/** Clamped to [0, 1], NaN → 0 (opacities and stop positions). */
const unit = (v: number) => (v >= 0 ? Math.min(v, 1) : 0);
const finite = (...v: number[]) => v.every(Number.isFinite);
const rule = (r: 0 | 1): CanvasFillRule => (r === 1 ? 'evenodd' : 'nonzero');

/**
 * Built up to the first verb lacking points, mirroring tiny-skia's `PathBuilder`: a LINE or
 * CUBIC with no open contour first moves to the last MOVE point ((0, 0) at the start),
 * consecutive MOVEs keep the last one, a CLOSE first or repeated is dropped.
 * `null` = defined but empty, like `finish() == None`: at most one verb kept, or bounds of
 * the kept points not finite in f32. Paints skip it, a clip to it clips everything.
 */
function buildPath(verbs: Uint8Array, p: Float32Array): Path2D | null {
  const path = new Path2D();
  let [minX, minY, maxX, maxY] = [Infinity, Infinity, -Infinity, -Infinity];
  const at = (x: number, y: number) => {
    // NaN propagates through min/max and fails the finite check below.
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x);
    maxY = Math.max(maxY, y);
  };
  let kept = 0;
  let last = -1; // last kept verb
  let needMove = true;
  let mx = 0;
  let my = 0; // last MOVE point; enters the bounds once a later verb keeps it
  const move = (x: number, y: number) => {
    if (last !== 0) kept++;
    last = 0;
    mx = x;
    my = y;
    needMove = false;
    path.moveTo(x, y);
  };
  const keep = (verb: number) => {
    if (last === 0) at(mx, my);
    kept++;
    last = verb;
  };
  let i = 0;
  for (const verb of verbs) {
    const need = verb === 2 ? 6 : verb === 3 ? 0 : 2;
    if (i + need > p.length) break;
    if (verb === 0) move(p[i], p[i + 1]);
    else if (verb === 3) {
      if (kept > 0 && last !== 3) {
        keep(3);
        path.closePath();
      }
      needMove = true;
    } else {
      if (needMove) move(mx, my);
      keep(verb);
      for (let k = i; k < i + need; k += 2) at(p[k], p[k + 1]);
      if (verb === 1) path.lineTo(p[i], p[i + 1]);
      else path.bezierCurveTo(p[i], p[i + 1], p[i + 2], p[i + 3], p[i + 4], p[i + 5]);
    }
    i += need;
  }
  if (last === 0) at(mx, my);
  // Width and height must not overflow f32 (tiny-skia `Rect::from_ltrb`).
  return kept > 1 && finite(minX, minY, maxX, maxY, Math.fround(maxX - minX), Math.fround(maxY - minY)) ? path : null;
}

/** Positions clamped, stable-sorted; `null` for fewer than 2 stops. */
function sortStops(stops: Stop[]): Stop[] | null {
  if (stops.length < 2) return null;
  return stops.map((s) => ({ position: unit(s.position), argb: s.argb })).sort((a, b) => a.position - b.position);
}

/** Fill or stroke style for `paint`, or `null` to skip it (ADR-0004 gradient rules). */
function style(ctx: Ctx2D, paint: Paint): string | CanvasGradient | null {
  if (paint.kind === 'solid') return rgba(paint.argb);
  const stops = sortStops(paint.stops);
  if (!stops) return null;
  let g: CanvasGradient;
  if (paint.kind === 'linear') {
    const { x0, y0, x1, y1 } = paint;
    const length = Math.fround(Math.hypot(x1 - x0, y1 - y0));
    if (!finite(x0, y0, x1, y1, length)) return null;
    if (length <= DEGENERATE) return rgba(stops[stops.length - 1].argb);
    g = ctx.createLinearGradient(x0, y0, x1, y1);
  } else {
    const { cx, cy, radius } = paint;
    if (!finite(cx, cy, radius) || !(radius > 0)) return null;
    if (radius <= DEGENERATE) return rgba(stops[stops.length - 1].argb);
    g = ctx.createRadialGradient(cx, cy, 0, cx, cy, radius);
  }
  for (const s of stops) g.addColorStop(s.position, rgba(s.argb));
  return g;
}

function drawVerticesWeb(
  ctx: Ctx2D,
  verts: Float32Array,
  indices: Uint16Array,
  paint: Paint,
  img: CanvasImageSource | null,
  fold: number,
  sample?: (scale: number) => CanvasImageSource,
): void {
  if (verts.length < 12 || indices.length < 3) return;
  if (img) {
    const [iw, ih] = imageSize(img);
    if (!(iw > 0 && ih > 0)) return;
    const opacity = unit(paint.kind === 'solid' ? ((paint.argb >>> 24) & 0xff) / 255 : 1) * fold;
    if (opacity <= 0) return;
    for (let k = 0; k + 2 < indices.length; k += 3) {
      const i0 = indices[k] * 4;
      const i1 = indices[k + 1] * 4;
      const i2 = indices[k + 2] * 4;
      const [x0, y0, u0, v0] = [verts[i0], verts[i0 + 1], verts[i0 + 2], verts[i0 + 3]];
      const [x1, y1, u1, v1] = [verts[i1], verts[i1 + 1], verts[i1 + 2], verts[i1 + 3]];
      const [x2, y2, u2, v2] = [verts[i2], verts[i2 + 1], verts[i2 + 2], verts[i2 + 3]];
      if (!finite(x0, y0, u0, v0, x1, y1, u1, v1, x2, y2, u2, v2)) continue;
      const du1 = (u1 - u0) * iw;
      const dv1 = (v1 - v0) * ih;
      const du2 = (u2 - u0) * iw;
      const dv2 = (v2 - v0) * ih;
      const det = du1 * dv2 - du2 * dv1;
      if (!Number.isFinite(det) || Math.abs(det) <= 1e-6) continue;
      const dx1 = x1 - x0;
      const dy1 = y1 - y0;
      const dx2 = x2 - x0;
      const dy2 = y2 - y0;
      const area2 = dx1 * dy2 - dy1 * dx2;
      if (!Number.isFinite(area2) || area2 === 0) continue;
      const a = (dx1 * dv2 - dx2 * dv1) / det;
      const b = (dy1 * dv2 - dy2 * dv1) / det;
      const c = (dx2 * du1 - dx1 * du2) / det;
      const d = (dy2 * du1 - dy1 * du2) / det;
      const tx = x0 - a * u0 * iw - c * v0 * ih;
      const ty = y0 - b * u0 * iw - d * v0 * ih;
      if (!finite(a, b, c, d, tx, ty)) continue;
      // Offset each clip edge ~0.55 local units outward along its normal (clamped miter) so Canvas2D AA
      // cannot bleed the background through shared internal triangle seams.
      const cx = (x0 + x1 + x2) / 3;
      const cy = (y0 + y1 + y2) / 3;
      const outward = (ax: number, ay: number, bx: number, by: number): [number, number] => {
        const ex = bx - ax;
        const ey = by - ay;
        const el = Math.hypot(ex, ey) || 1;
        let nx = -ey / el;
        let ny = ex / el;
        if (nx * ((ax + bx) * 0.5 - cx) + ny * ((ay + by) * 0.5 - cy) < 0) {
          nx = -nx;
          ny = -ny;
        }
        return [nx, ny];
      };
      const n01 = outward(x0, y0, x1, y1);
      const n12 = outward(x1, y1, x2, y2);
      const n20 = outward(x2, y2, x0, y0);
      const expand = (x: number, y: number, na: [number, number], nb: [number, number]): [number, number] => {
        const bx = na[0] + nb[0];
        const by = na[1] + nb[1];
        const bl = Math.hypot(bx, by);
        if (bl <= 1e-6) return [x + na[0] * 0.55, y + na[1] * 0.55];
        const ux = bx / bl;
        const uy = by / bl;
        const step = Math.min(1.5, 0.55 / Math.max(0.35, ux * na[0] + uy * na[1]));
        return [x + ux * step, y + uy * step];
      };
      const [px0, py0] = expand(x0, y0, n20, n01);
      const [px1, py1] = expand(x1, y1, n01, n12);
      const [px2, py2] = expand(x2, y2, n12, n20);
      if (!finite(px0, py0, px1, py1, px2, py2)) continue;
      ctx.save();
      try {
        ctx.globalAlpha *= opacity;
        ctx.beginPath();
        ctx.moveTo(px0, py0);
        ctx.lineTo(px1, py1);
        ctx.lineTo(px2, py2);
        ctx.closePath();
        ctx.clip();
        ctx.transform(a, b, c, d, tx, ty);
        const scale = projectedPixelScale(ctx.getTransform());
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = scale < 1 ? 'high' : 'low';
        ctx.drawImage(sample?.(scale) ?? img, 0, 0, iw, ih);
      } finally {
        ctx.restore();
      }
    }
    return;
  }
  const s = style(ctx, paint);
  if (!s) return;
  ctx.fillStyle = s;
  for (let k = 0; k + 2 < indices.length; k += 3) {
    const i0 = indices[k] * 4;
    const i1 = indices[k + 1] * 4;
    const i2 = indices[k + 2] * 4;
    const [x0, y0, x1, y1, x2, y2] = [verts[i0], verts[i0 + 1], verts[i1], verts[i1 + 1], verts[i2], verts[i2 + 1]];
    if (!finite(x0, y0, x1, y1, x2, y2)) continue;
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.closePath();
    ctx.fill();
  }
}

/** Frees an `ImageBitmap` now instead of at GC. */
const close = (img: CanvasImageSource | null | undefined) => void (img as Partial<ImageBitmap> | null)?.close?.();
const sameBytes = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);
const sameFloats = (a: Float32Array, b: Float32Array) =>
  a.length === b.length && a.every((v, i) => Object.is(v, b[i]));

interface HeldImage {
  bytes: Uint8Array;
  /** `null` while decoding or after a failure: IMAGE is skipped. */
  img: CanvasImageSource | null;
  mips?: ImageMipmaps;
}

/** Replays draw list v1 on Canvas2D (ADR-0004 replay rules); keeps paths, images and layers across frames. */
export class Replayer {
  private paths = new Map<number, Path2D | null>();
  private pathRaw = new Map<number, { verbs: Uint8Array; points: Float32Array }>();
  private pathVersions = new Map<number, number>();
  private nextVersion = 1;
  private images = new Map<number, HeldImage>();
  private imageVersions = new Map<number, number>();
  private pending = new Set<Promise<void>>();
  /** Pooled layer contexts, shrinking unused tail depths after idle frames. */
  private pool = new LayerPool();
  private effectCache: EffectCache;

  constructor(
    private host: ReplayHost,
    private onImageDecoded?: () => void,
    effectCacheMaxBytes = DEFAULT_EFFECT_CACHE_BYTES,
  ) {
    this.effectCache = new EffectCache(effectCacheMaxBytes);
  }

  private sampleImage(held: HeldImage, image: CanvasImageSource, scale: number): CanvasImageSource {
    if (!(scale > 0 && scale <= 0.5)) return image;
    held.mips ??= new ImageMipmaps(image, (width, height) => this.host.createLayer(width, height));
    return held.mips.sample(scale);
  }

  /** Closes entries still open at the end; never pops the host's own state. */
  replay(ctx: Ctx2D, cmds: Command[]): void {
    this.pool.beginFrame();
    const stack: Entry[] = [];
    let target = ctx;
    let depth = 0;
    /** Opacity of the collapsed layer being drawn into, else 1 (IMAGE sets its own alpha). */
    let fold = 1;
    const pop = () => {
      const e = stack.pop();
      if (!e) return;
      fold = 1;
      e.ctx.restore();
      switch (e.kind) {
        case 'save':
        case 'cappedMaskBegin':
        case 'cappedMaskContent':
          return;
        case 'layer':
          depth--;
          target = e.parent!;
          if (e.effectStack && e.effectStack.length > 0) {
            const { width, height } = e.ctx.canvas;
            const gpu = this.host.gpuEffects && 'filter' in e.ctx && gpuStack(e.effectStack);
            const s0 = gpu ? this.scratch(0, width, height) : null;
            const s1 = gpu ? this.scratch(1, width, height) : null;
            if (s0 && s1) applyEffectStackGpu(e.ctx, target, s0, s1, e.effectStack);
            else applyEffectStack(e.ctx, target, e.effectStack);
          } else if (e.effect) {
            if (this.host.gpuEffects && 'filter' in e.ctx) {
              const s0 = this.scratch(0, e.ctx.canvas.width, e.ctx.canvas.height);
              const s1 = e.effect.effect === 2 ? this.scratch(1, e.ctx.canvas.width, e.ctx.canvas.height) : s0;
              if (s0 && s1) applyEffectGpu(e.ctx, s0, s1, e.effect);
              else applyEffect(e.ctx, e.effect);
            } else {
              applyEffect(e.ctx, e.effect);
            }
          }
          target.save();
          try {
            if (e.cacheKey) {
              this.effectCache.set(
                e.cacheKey,
                e.ctx.canvas.width,
                e.ctx.canvas.height,
                e.ctx,
                this.host.createLayer.bind(this.host),
              );
            }
            target.setTransform(1, 0, 0, 1, 0, 0);
            target.globalAlpha = e.opacity!;
            target.globalCompositeOperation = e.blend!;
            target.drawImage(e.ctx.canvas, 0, 0);
          } finally {
            target.restore();
          }
          return;
        case 'maskPhase':
          depth -= 2;
          target = e.parent!;
          return;
        case 'maskContent':
          depth -= 2;
          compositeMasked(e.parent!, e.ctx, e.maskCtx!, e.inverted!);
          target = e.parent!;
          return;
      }
    };
    try {
      for (let i = 0; i < cmds.length; i++) {
        const c = cmds[i];
        switch (c.op) {
          case 'definePath':
          case 'updatePath': {
            const prev = this.pathRaw.get(c.id);
            if (!prev || !sameBytes(prev.verbs, c.verbs) || !sameFloats(prev.points, c.points)) {
              this.pathRaw.set(c.id, { verbs: c.verbs.slice(), points: c.points.slice() });
              this.paths.set(c.id, buildPath(c.verbs, c.points));
              this.pathVersions.set(c.id, this.nextVersion++);
            }
            break;
          }
          case 'freePath':
            this.paths.delete(c.id);
            this.pathRaw.delete(c.id);
            this.pathVersions.set(c.id, this.nextVersion++);
            break;
          case 'save':
            target.save();
            stack.push({ kind: 'save', ctx: target });
            break;
          case 'restore':
          case 'layerEnd':
            pop();
            break;
          case 'transform':
            target.transform(...c.m);
            break;
          case 'clipPath': {
            const path = this.paths.get(c.pathId);
            // A non-finite matrix skips the clip (Canvas2D would ignore just the transform).
            if (path === undefined || !finite(...c.m)) break;
            const t = target.getTransform();
            target.transform(...c.m);
            target.clip(path ?? new Path2D(), rule(c.rule));
            target.setTransform(t.a, t.b, t.c, t.d, t.e, t.f);
            break;
          }
          case 'fill': {
            const path = this.paths.get(c.pathId);
            const s = path && style(target, c.paint);
            if (!s) break;
            target.fillStyle = s;
            target.fill(path, rule(c.rule));
            break;
          }
          case 'stroke': {
            const path = this.paths.get(c.pathId);
            if (!path || !(c.thickness > 0 && c.thickness < Infinity)) break;
            const s = style(target, c.paint);
            if (!s) break;
            target.strokeStyle = s;
            target.lineWidth = c.thickness;
            target.lineCap = CAP[c.cap];
            target.lineJoin = JOIN[c.join];
            target.miterLimit = Number.isFinite(c.miterLimit) ? Math.max(c.miterLimit, 1) : 4;
            target.stroke(path);
            break;
          }
          case 'effectStackBegin':
          case 'effectBegin':
          case 'layerBegin': {
            // Exactly one draw then LAYER_END: that draw with the layer's alpha and blend, no offscreen.
            if (c.op === 'layerBegin' && depth < MAX_LAYER_DEPTH && DRAWS.has(cmds[i + 1]?.op) && cmds[i + 2]?.op === 'layerEnd') {
              target.save();
              fold = unit(c.opacity);
              target.globalAlpha = fold;
              target.globalCompositeOperation = BLEND[c.blend];
              stack.push({ kind: 'save', ctx: target });
              break;
            }
            let cacheKey: string | undefined;
            if (c.op !== 'layerBegin' && depth < MAX_LAYER_DEPTH) {
              const t = target.getTransform();
              const scan = scanEffectSubtree({
                width: ctx.canvas.width,
                height: ctx.canvas.height,
                gpuEffects: Boolean(this.host.gpuEffects),
                matrix: [t.a, t.b, t.c, t.d, t.e, t.f],
                root: c,
                cmds,
                startIndex: i,
                getPathVersion: (id) => this.pathVersions.get(id) ?? 0,
                getImageVersion: (id) => this.imageVersions.get(id) ?? 0,
                hasDecodedImage: (id) => Boolean(this.images.get(id)?.img),
              });
              if (scan.cacheable && scan.key) {
                const hit = this.effectCache.get(scan.key);
                if (hit) {
                  target.save();
                  try {
                    target.setTransform(1, 0, 0, 1, 0, 0);
                    target.globalAlpha = unit(c.opacity);
                    target.globalCompositeOperation = BLEND[c.blend];
                    target.drawImage(hit.canvas, 0, 0);
                  } finally {
                    target.restore();
                  }
                  fold = 1;
                  i = scan.endIndex;
                  break;
                }
                cacheKey = scan.key;
              }
            }
            const layer = depth < MAX_LAYER_DEPTH ? this.layer(depth, ctx.canvas.width, ctx.canvas.height) : null;
            if (!layer) {
              target.save();
              stack.push({ kind: 'save', ctx: target });
              break;
            }
            prepareLayer(layer, target.getTransform());
            stack.push({
              kind: 'layer', ctx: layer, parent: target, opacity: unit(c.opacity), blend: BLEND[c.blend],
              effect: c.op === 'effectBegin' ? c : undefined,
              effectStack: c.op === 'effectStackBegin' ? c.effects : undefined,
              cacheKey,
            });
            target = layer;
            depth++;
            break;
          }
          case 'defineImage':
            this.defineImage(c.id, c.mime, c.bytes);
            break;
          case 'image': {
            const image = this.images.get(c.id);
            const img = image?.img;
            if (!image || !img || !(c.width > 0 && c.height > 0) || !finite(c.x, c.y, c.width, c.height)) break;
            target.save();
            try {
              target.globalAlpha = unit(c.opacity) * fold;
              target.imageSmoothingEnabled = true;
              const [iw, ih] = imageSize(img);
              const scale = iw > 0 && ih > 0
                ? projectedPixelScale(target.getTransform(), c.width / iw, c.height / ih)
                : 1;
              target.imageSmoothingQuality = scale < 1 ? 'high' : 'low';
              target.drawImage(this.sampleImage(image, img, scale), c.x, c.y, c.width, c.height);
            } finally {
              target.restore();
            }
            break;
          }
          case 'vertices': {
            const image = c.imageId > 0 ? this.images.get(c.imageId) : undefined;
            const img = image?.img ?? null;
            drawVerticesWeb(
              target,
              c.vertices,
              c.indices,
              c.paint,
              img,
              fold,
              image && img ? (scale) => this.sampleImage(image, img, scale) : undefined,
            );
            break;
          }
          case 'maskBegin': {
            const maskCtx =
              depth + 2 <= MAX_LAYER_DEPTH ? this.layer(depth, ctx.canvas.width, ctx.canvas.height) : null;
            const contentCtx = maskCtx ? this.layer(depth + 1, ctx.canvas.width, ctx.canvas.height) : null;
            if (!maskCtx || !contentCtx) {
              target.save();
              stack.push({ kind: 'cappedMaskBegin', ctx: target });
              break;
            }
            const t = target.getTransform();
            prepareLayer(maskCtx, t);
            stack.push({
              kind: 'maskPhase', ctx: maskCtx, parent: target, contentCtx, transform: t,
              luminance: c.mode === 1 || c.mode === 3, inverted: c.mode === 2 || c.mode === 3,
            });
            target = maskCtx;
            depth += 2;
            fold = 1;
            break;
          }
          case 'maskContent': {
            const idx = findMaskEntry(stack, false);
            if (idx < 0) break;
            while (stack.length > idx + 1) pop();
            const e = stack.pop()!;
            fold = 1;
            if (e.kind === 'cappedMaskBegin') {
              e.ctx.restore();
              e.ctx.save();
              stack.push({ kind: 'cappedMaskContent', ctx: e.ctx });
              break;
            }
            e.ctx.restore();
            if (e.luminance) applyLuminance(e.ctx);
            const contentCtx = e.contentCtx!;
            prepareLayer(contentCtx, e.transform!);
            stack.push({ kind: 'maskContent', ctx: contentCtx, parent: e.parent, maskCtx: e.ctx, inverted: e.inverted });
            target = contentCtx;
            break;
          }
          case 'maskEnd': {
            const idx = findMaskEntry(stack, true);
            if (idx < 0) break;
            while (stack.length > idx + 1) pop();
            pop();
            break;
          }
        }
      }
    } finally {
      // Also after a throw: the host's saves stay balanced and no layer clip is left behind.
      while (stack.length > 0) {
        try {
          pop();
        } catch {
          // keep popping
        }
      }
      this.pool.endFrame();
    }
  }

  /** Settles when no decode is pending. */
  async imagesReady(): Promise<void> {
    while (this.pending.size > 0) await Promise.all(this.pending);
  }

  /** Drops paths, images, cached effect bitmaps and layers; pending decodes are ignored when they finish. */
  clear(): void {
    for (const held of this.images.values()) close(held.img);
    this.paths.clear();
    this.pathRaw.clear();
    this.pathVersions.clear();
    this.images.clear();
    this.imageVersions.clear();
    this.pool.clear();
    this.effectCache.clear();
  }

  /** Frees the offscreen layers; the next frame that needs one makes it again. */
  releaseLayers(): void {
    this.pool.clear();
  }

  /** Current pooled layer count (diagnostics/tests). */
  get pooledLayerCount(): number {
    return this.pool.layerCount;
  }

  /** Current effect bitmap cache diagnostics (hits, misses, entries, bytes). */
  get effectCacheStats(): { hits: number; misses: number; size: number; byteSize: number } {
    return {
      hits: this.effectCache.hits,
      misses: this.effectCache.misses,
      size: this.effectCache.size,
      byteSize: this.effectCache.byteSize,
    };
  }

  private scratch(index: number, w: number, h: number): Ctx2D | null {
    return this.pool.getScratch(index, w, h, this.host.createLayer.bind(this.host));
  }

  /** Pooled layer of the target's pixel size; `null` for a zero size or when the host cannot make one (acts as SAVE). */
  private layer(depth: number, w: number, h: number): Ctx2D | null {
    return this.pool.getLayer(depth, w, h, this.host.createLayer.bind(this.host));
  }

  private defineImage(id: number, mime: 0 | 1, bytes: Uint8Array): void {
    const held = this.images.get(id);
    if (held && sameBytes(held.bytes, bytes)) return;
    close(held?.img);
    const entry: HeldImage = { bytes, img: null };
    this.images.set(id, entry);
    this.imageVersions.set(id, this.nextVersion++);
    // The executor turns a synchronous throw of the host into a failed decode.
    const done: Promise<void> = new Promise<CanvasImageSource>((resolve) => resolve(this.host.decodeImage(bytes, MIME[mime])))
      .then(
        (img) => {
          if (this.images.get(id) !== entry) return close(img); // replaced or cleared meanwhile
          entry.img = img;
          this.imageVersions.set(id, this.nextVersion++);
          try {
            this.onImageDecoded?.();
          } catch (e) {
            console.error(e); // never reject `imagesReady`
          }
        },
        () => undefined, // a decode failure leaves the id undrawable
      )
      .finally(() => this.pending.delete(done));
    this.pending.add(done);
  }

}
