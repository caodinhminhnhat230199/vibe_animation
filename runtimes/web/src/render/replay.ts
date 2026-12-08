import type { Command } from './decode';

/** Path2D objects keyed by draw-list path id. */
export class PathCache {
  private paths = new Map<number, Path2D>();

  define(id: number, verbs: Uint8Array, points: Float32Array): void {
    const path = new Path2D();
    let i = 0;
    for (const verb of verbs) {
      switch (verb) {
        case 0:
          path.moveTo(points[i], points[i + 1]);
          i += 2;
          break;
        case 1:
          path.lineTo(points[i], points[i + 1]);
          i += 2;
          break;
        case 2:
          path.bezierCurveTo(points[i], points[i + 1], points[i + 2], points[i + 3], points[i + 4], points[i + 5]);
          i += 6;
          break;
        case 3:
          path.closePath();
          break;
      }
    }
    this.paths.set(id, path);
  }

  get(id: number): Path2D | undefined {
    return this.paths.get(id);
  }

  clear(): void {
    this.paths.clear();
  }
}

const rgba = (argb: number) =>
  `rgba(${(argb >>> 16) & 255},${(argb >>> 8) & 255},${argb & 255},${((argb >>> 24) & 255) / 255})`;

export function replay(ctx: CanvasRenderingContext2D, cmds: Command[], cache: PathCache): void {
  for (const c of cmds) {
    switch (c.op) {
      case 'definePath':
        cache.define(c.id, c.verbs, c.points);
        break;
      case 'save':
        ctx.save();
        break;
      case 'restore':
        ctx.restore();
        break;
      case 'transform':
        ctx.transform(...c.m);
        break;
      case 'fill': {
        if (c.paint.kind !== 'solid') break; // gradients: Task 7
        const path = cache.get(c.pathId);
        if (!path) break; // path cache was lost; skip until the next DEFINE_PATH
        ctx.fillStyle = rgba(c.paint.argb);
        ctx.fill(path, c.rule === 1 ? 'evenodd' : 'nonzero');
        break;
      }
    }
  }
}
