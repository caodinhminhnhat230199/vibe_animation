import type { Command, Paint, Stop } from './decode';

export type Ctx2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

export interface ReplayHost {
  /** A transparent 2D context of this pixel size, used for LAYER_BEGIN. */
  createLayer(width: number, height: number): Ctx2D;
  decodeImage(bytes: Uint8Array, mime: 'png' | 'jpeg'): Promise<CanvasImageSource>;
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

const rgba = (argb: number) =>
  `rgba(${(argb >>> 16) & 255},${(argb >>> 8) & 255},${argb & 255},${((argb >>> 24) & 255) / 255})`;
/** Clamped to [0, 1], NaN → 0 (opacities and stop positions). */
const unit = (v: number) => (v >= 0 ? Math.min(v, 1) : 0);
const finite = (...v: number[]) => v.every(Number.isFinite);
const rule = (r: 0 | 1): CanvasFillRule => (r === 1 ? 'evenodd' : 'nonzero');

/**
 * Built up to the first verb lacking points; a first verb other than MOVE starts at (0, 0).
 * `null` = defined but empty, like tiny-skia's `finish() == None`: no segment, or bounds
 * that are not finite in f32. Paints skip it, a clip to it clips everything.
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
  let segments = 0;
  let i = 0;
  if (verbs.length > 0 && verbs[0] !== 0) {
    path.moveTo(0, 0);
    at(0, 0);
  }
  for (const verb of verbs) {
    const need = verb === 2 ? 6 : verb === 3 ? 0 : 2;
    if (i + need > p.length) break;
    if (verb === 0) path.moveTo(p[i], p[i + 1]);
    else if (verb === 1) path.lineTo(p[i], p[i + 1]);
    else if (verb === 2) path.bezierCurveTo(p[i], p[i + 1], p[i + 2], p[i + 3], p[i + 4], p[i + 5]);
    else path.closePath();
    for (let k = i; k < i + need; k += 2) at(p[k], p[k + 1]);
    if (verb === 1 || verb === 2) segments++;
    i += need;
  }
  // Width and height must not overflow f32 (tiny-skia `Rect::from_ltrb`).
  return segments > 0 && finite(minX, minY, maxX, maxY, Math.fround(maxX - minX), Math.fround(maxY - minY)) ? path : null;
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

const sameBytes = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);

interface HeldImage {
  bytes: Uint8Array;
  /** `null` while decoding or after a failure: IMAGE is skipped. */
  img: CanvasImageSource | null;
}

/** One stack for SAVE and LAYER_BEGIN; `parent` is set for a layer. */
interface Entry {
  ctx: Ctx2D;
  parent?: Ctx2D;
  opacity?: number;
  blend?: GlobalCompositeOperation;
}

/** Replays draw list v1 on Canvas2D (ADR-0004 replay rules); keeps paths, images and layers across frames. */
export class Replayer {
  private paths = new Map<number, Path2D | null>();
  private images = new Map<number, HeldImage>();
  private pending = new Set<Promise<void>>();
  /** Pooled layer contexts, one per depth. */
  private layers: Ctx2D[] = [];

  constructor(
    private host: ReplayHost,
    private onImageDecoded?: () => void,
  ) {}

  /** Closes entries still open at the end; never pops the host's own state. */
  replay(ctx: Ctx2D, cmds: Command[]): void {
    const stack: Entry[] = [];
    let target = ctx;
    let depth = 0;
    const pop = () => {
      const e = stack.pop();
      if (!e) return;
      e.ctx.restore();
      if (!e.parent) return;
      depth--;
      target = e.parent;
      target.save();
      target.setTransform(1, 0, 0, 1, 0, 0);
      target.globalAlpha = e.opacity!;
      target.globalCompositeOperation = e.blend!;
      target.drawImage(e.ctx.canvas, 0, 0);
      target.restore();
    };
    for (const c of cmds) {
      switch (c.op) {
        case 'definePath':
        case 'updatePath':
          this.paths.set(c.id, buildPath(c.verbs, c.points));
          break;
        case 'freePath':
          this.paths.delete(c.id);
          break;
        case 'save':
          target.save();
          stack.push({ ctx: target });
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
          if (path === undefined) break;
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
        case 'layerBegin': {
          const layer = depth < MAX_LAYER_DEPTH ? this.layer(depth, ctx.canvas.width, ctx.canvas.height) : null;
          if (!layer) {
            target.save();
            stack.push({ ctx: target });
            break;
          }
          const t = target.getTransform();
          layer.setTransform(1, 0, 0, 1, 0, 0);
          layer.clearRect(0, 0, layer.canvas.width, layer.canvas.height);
          layer.save();
          layer.setTransform(t);
          stack.push({ ctx: layer, parent: target, opacity: unit(c.opacity), blend: BLEND[c.blend] });
          target = layer;
          depth++;
          break;
        }
        case 'defineImage':
          this.defineImage(c.id, c.mime, c.bytes);
          break;
        case 'image': {
          const img = this.images.get(c.id)?.img;
          if (!img || !(c.width > 0 && c.height > 0)) break;
          target.save();
          target.globalAlpha = unit(c.opacity);
          target.imageSmoothingEnabled = true;
          target.imageSmoothingQuality = 'low';
          target.drawImage(img, c.x, c.y, c.width, c.height);
          target.restore();
          break;
        }
      }
    }
    while (stack.length > 0) pop();
  }

  /** Settles when no decode is pending. */
  async imagesReady(): Promise<void> {
    while (this.pending.size > 0) await Promise.all(this.pending);
  }

  /** Drops paths, images and layers; pending decodes are ignored when they finish. */
  clear(): void {
    this.paths.clear();
    this.images.clear();
    this.layers = [];
  }

  /** Pooled layer of the target's pixel size; `null` when the host cannot make one (acts as SAVE). */
  private layer(depth: number, w: number, h: number): Ctx2D | null {
    const held = this.layers[depth];
    if (held && held.canvas.width === w && held.canvas.height === h) return held;
    try {
      return (this.layers[depth] = this.host.createLayer(w, h));
    } catch {
      return null;
    }
  }

  private defineImage(id: number, mime: 0 | 1, bytes: Uint8Array): void {
    const held = this.images.get(id);
    if (held && sameBytes(held.bytes, bytes)) return;
    const entry: HeldImage = { bytes, img: null };
    this.images.set(id, entry);
    const done: Promise<void> = this.host
      .decodeImage(bytes, MIME[mime])
      .then(
        (img) => {
          if (this.images.get(id) !== entry) return; // replaced or cleared meanwhile
          entry.img = img;
          this.onImageDecoded?.();
        },
        () => undefined, // a decode failure leaves the id undrawable
      )
      .finally(() => this.pending.delete(done));
    this.pending.add(done);
  }
}
