import type { EditorCore } from '../core/editor-core';
import { EditorError, type Pt2 } from '../core/types';
import type { Store } from '../store/store';
import { defaultBrush, type BrushSettings, type Camera, type UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import type { KeyIn, PointerIn, Tool } from './tool';

type Core = Pick<EditorCore, 'artboard' | 'callTool' | 'animations'>;
/** x, y in artboard units and pressure 0..1. */
type Point = [number, number, number];

const MAX_POINTS = 128; // of one stroke in the core
const MAX_SAMPLES = 20_000; // a pointer held down for minutes
const CLOSE = 8; // screen px between the ends of a closed stroke
const WIDTHS = [0.5, 200] as const;

/** `points` without the ones closer than `tolerance` to the line around them; coarser until at most `limit` are left. */
export function simplify(points: Point[], tolerance: number, limit: number): Point[] {
  const keep = new Uint8Array(points.length);
  keep[0] = keep[points.length - 1] = 1;
  const stack: [number, number][] = [[0, points.length - 1]]; // no recursion: a stroke may hold thousands of points
  while (stack.length > 0) {
    const [from, to] = stack.pop()!;
    const [a, b] = [points[from], points[to]];
    const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    const size = dx * dx + dy * dy;
    let [far, at] = [tolerance, -1];
    for (let i = from + 1; i < to; i++) {
      const [x, y] = points[i];
      const t = size === 0 ? 0 : Math.min(1, Math.max(0, ((x - a[0]) * dx + (y - a[1]) * dy) / size));
      const d = Math.hypot(x - a[0] - t * dx, y - a[1] - t * dy);
      if (d > far) [far, at] = [d, i];
    }
    if (at >= 0) {
      keep[at] = 1;
      stack.push([from, at], [at, to]);
    }
  }
  const left = points.filter((_, i) => keep[i]);
  return left.length > limit ? simplify(left, tolerance * 1.5, limit) : left;
}

/**
 * Draws by hand: each drag becomes one brush stroke of the core (`brush_stroke`) and one undo step. The tool stays
 * active for the next stroke, the drag itself shows a plain line, and `[` `]` change the width.
 */
export class BrushTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  #points: Point[] | null = null;

  constructor(core: Core, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
  }

  get #brush(): BrushSettings {
    return this.#ui.get().brush ?? defaultBrush;
  }

  #at(p: PointerIn): Point {
    const [x, y] = toArtboard(this.#ui.get().camera, [p.x, p.y]);
    return [x, y, p.pressure ?? 1];
  }

  down(p: PointerIn): void {
    this.#points = this.#core.artboard() ? [this.#at(p)] : null;
  }

  move(p: PointerIn): void {
    const next = this.#at(p);
    const last = this.#points?.at(-1);
    if (!this.#points || !last || this.#points.length >= MAX_SAMPLES) return;
    if (last[0] !== next[0] || last[1] !== next[1]) this.#points.push(next);
  }

  up(): void {
    const drawn = this.#points;
    this.#points = null;
    if (!drawn) return;
    const { kind, color, width, wobble, fill, boil } = this.#brush;
    const zoom = this.#ui.get().camera.zoom;
    const [first, last] = [drawn[0], drawn[drawn.length - 1]];
    const closed = drawn.length >= 8 && Math.hypot(last[0] - first[0], last[1] - first[1]) * zoom < CLOSE;
    let points = drawn.length > 1 ? simplify(drawn, 0.75 / zoom, MAX_POINTS) : drawn;
    if (closed && points.length > 3) points = points.slice(0, -1); // the core joins the ends itself
    const length = points.slice(1).reduce((sum, [x, y], i) => sum + Math.hypot(x - points[i][0], y - points[i][1]), 0);
    if (length * zoom < 1) points = [first, [first[0] + width / 4, first[1], first[2]]]; // a click: a dot
    const isClosed = closed && points.length >= 3;
    const animation = this.#core.animations().find((a) => a.id === this.#ui.get().animation)?.id;
    try {
      const out = this.#core.callTool('brush_stroke', {
        name: 'Brush', brush: kind, wobble, seed: Math.floor(Math.random() * 2 ** 31),
        strokes: [{ points, width, color, closed: isClosed, ...(isClosed && fill && { fill }) }],
        ...(boil && { boil: { ...(animation !== undefined && { animationId: animation }) } }),
      });
      if (out.kind !== 'json') return;
      const made = out.value as { id: number; animationId?: number };
      this.#ui.set({ selection: [made.id], status: '', ...(made.animationId !== undefined && { animation: made.animationId }) });
    } catch (e) {
      if (!(e instanceof EditorError)) throw e;
      this.#ui.set({ status: e.message });
    }
  }

  cancel(): void {
    this.#points = null;
  }

  key(k: KeyIn): boolean {
    if (k.key === 'Escape') {
      if (this.#points) this.cancel();
      else this.#ui.set({ tool: 'select' });
      return true;
    }
    if (k.mod || k.alt || (k.key !== '[' && k.key !== ']')) return false;
    const width = this.#brush.width * (k.key === ']' ? 1.25 : 0.8);
    this.#ui.set({ brush: { ...this.#brush, width: Math.min(WIDTHS[1], Math.max(WIDTHS[0], Math.round(width * 10) / 10)) } });
    return true;
  }

  cursor(): string {
    return 'crosshair';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    if (!this.#points) return;
    ctx.save();
    ctx.strokeStyle = this.#brush.color;
    ctx.lineWidth = Math.max(1, this.#brush.width * camera.zoom);
    ctx.lineCap = ctx.lineJoin = 'round';
    ctx.beginPath();
    this.#points.forEach(([x, y], i) => {
      const at: Pt2 = toScreen(camera, [x, y]);
      if (i === 0) ctx.moveTo(at[0], at[1]);
      ctx.lineTo(at[0], at[1]);
    });
    ctx.stroke();
    ctx.restore();
  }
}
