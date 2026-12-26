import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type { Command, NewObject, Pt2, Rect, ShapeKind } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard } from '../viewport/camera';
import { drawGuides } from '../viewport/overlay';
import { snapPoint, type Guide } from './snap';
import { resolveCreationTarget, type CreationTarget } from './target';
import { DRAG, tolerance, type KeyIn, type PointerIn, type Tool } from './tool';

type Core = Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'artboard' | 'snapTargets'> &
  Partial<Pick<EditorCore, 'tree' | 'path'>>;

/** What the drawing tools make: a boxed shape, or a line between two points. */
export type DrawKind = ShapeKind | 'line' | 'arrow';

interface Gesture {
  parentId: number;
  toLocal: CreationTarget['toLocal'];
  screen: Pt2; // pointer-down, screen
  from: Pt2; // pointer-down, artboard
  targets: Rect[]; // snap targets, read at pointer-down
  started: boolean; // moved past the 3 px threshold
  created: number | null; // the Shape of the last apply
}

/** The box dragged from `from` to `to` (artboard space, `w, h ≥ 0`); ⇧ squares it, ⌥ grows it from `from` as the center. */
export function dragRect(from: Pt2, to: Pt2, o: { square: boolean; fromCenter: boolean }): Rect {
  let dx = to[0] - from[0];
  let dy = to[1] - from[1];
  if (o.square) {
    const s = Math.max(Math.abs(dx), Math.abs(dy));
    dx = Math.sign(dx || 1) * s;
    dy = Math.sign(dy || 1) * s;
  }
  const [x0, y0] = o.fromCenter ? [from[0] - dx, from[1] - dy] : from;
  const [x1, y1] = [from[0] + dx, from[1] + dy];
  return [Math.min(x0, x1), Math.min(y0, y1), Math.abs(x1 - x0), Math.abs(y1 - y0)];
}

const HEAD = 12; // arrow head length, artboard units
const HEAD_ANGLE = Math.PI / 6;

/** `to` turned about `from` to the nearest 45° step, at the length the pointer covers along that step. */
export function snapAngle(from: Pt2, to: Pt2): Pt2 {
  const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
  const step = Math.round(Math.atan2(dy, dx) / (Math.PI / 4));
  // Exact unit steps: cos(90°) is not 0 in floating point.
  const [ux, uy] = [[1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0], [-1, -1], [0, -1], [1, -1]][(step + 8) % 8];
  const along = (dx * ux + dy * uy) / (ux * ux + uy * uy);
  return [from[0] + ux * along, from[1] + uy * along];
}

/** A stroked Shape from `from` to `to` (the parent's space); an arrow has its head, a second path, at `to`. */
export function lineObject(parentId: number, from: Pt2, to: Pt2, arrow: boolean): NewObject {
  const [cx, cy] = [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2];
  const path = (points: Pt2[]): NewObject =>
    ({ type: 'PointsPath', children: points.map(([x, y]) => ({ type: 'Vertex', props: { x: x - cx, y: y - cy } })) });
  const angle = Math.atan2(to[1] - from[1], to[0] - from[0]);
  const size = Math.min(HEAD, Math.hypot(to[0] - from[0], to[1] - from[1]) * 0.4);
  const wing = (turn: number): Pt2 => [to[0] - size * Math.cos(angle + turn), to[1] - size * Math.sin(angle + turn)];
  return {
    type: 'Shape', parentId, props: { name: arrow ? 'Arrow' : 'Line', x: cx, y: cy },
    children: [
      path([from, to]),
      ...(arrow ? [path([wing(HEAD_ANGLE), to, wing(-HEAD_ANGLE)])] : []),
      { type: 'Stroke', props: { thickness: 2, cap: 'round', join: 'round' }, children: [{ type: 'SolidColor', props: { color: '#FF000000' } }] },
    ],
  };
}

/**
 * Rectangle/Ellipse/Polygon/Star/Line/Arrow: a drag draws as one transaction (Call 13), a click drops a 100 × 100
 * shape or a 100 long line. A drag that ends with zero area (a line: zero length) creates nothing.
 */
export class ShapeTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #kind: DrawKind;
  readonly #live: LiveEdit;
  #g: Gesture | null = null;
  #guides: Guide[] = [];

  constructor(core: Core, ui: Store<UiState>, kind: DrawKind) {
    this.#core = core;
    this.#ui = ui;
    this.#kind = kind;
    this.#live = new LiveEdit(core);
  }

  down(p: PointerIn): void {
    if (this.#g) this.cancel(); // a gesture that never saw its pointer-up
    const board = this.#core.artboard();
    if (!board) return;
    const target = resolveCreationTarget(this.#core, this.#ui.get().selection, board.id);
    const targets = this.#core.snapTargets([]);
    const from = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), targets, p);
    this.#g = { parentId: target.parentId, toLocal: target.toLocal, screen: [p.x, p.y], from, targets, started: false, created: null };
  }

  /** The point snapped to the targets or the pixel grid (Call 14), unless ⌘/Ctrl is held; sets the guides. */
  #snap(a: Pt2, targets: Rect[], p: PointerIn): Pt2 {
    if (p.mod) {
      this.#guides = [];
      return a;
    }
    const s = snapPoint(a, targets, tolerance(this.#ui.get().camera.zoom));
    this.#guides = s.guides;
    return s.p;
  }

  move(p: PointerIn): void {
    const g = this.#g;
    if (!g) return;
    if (!g.started && Math.hypot(p.x - g.screen[0], p.y - g.screen[1]) < DRAG) return;
    g.started = true;
    const to = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), g.targets, p);
    if (p.shift && this.#isLine) this.#guides = []; // the end leaves the snapped point
    else if (p.shift) {
      // ⇧ squares the box to its dominant axis: the other axis does not follow the pointer, so it shows no guide.
      const axis = Math.abs(to[0] - g.from[0]) >= Math.abs(to[1] - g.from[1]) ? 'x' : 'y';
      this.#guides = this.#guides.filter((gd) => gd.axis === axis);
    }
    const [a, b] = [g.toLocal(g.from), g.toLocal(to)];
    if (![...a, ...b].every(Number.isFinite)) return; // keep the last valid shape
    g.created = null; // rolled back with the transaction
    const add = this.#command(g.parentId, a, b, p);
    if (!add) return this.#live.cancel();
    g.created = this.#live.change(() => [add], 'preview')[0] ?? null;
  }

  get #isLine(): boolean {
    return this.#kind === 'line' || this.#kind === 'arrow';
  }

  /** What a drag from `a` to `b` creates; null for zero area or length. */
  #command(parentId: number, a: Pt2, b: Pt2, p: Pick<PointerIn, 'shift' | 'alt'>): Command | null {
    if (this.#kind === 'line' || this.#kind === 'arrow') {
      const to = p.shift ? snapAngle(a, b) : b;
      const from: Pt2 = p.alt ? [2 * a[0] - to[0], 2 * a[1] - to[1]] : a;
      if (from[0] === to[0] && from[1] === to[1]) return null;
      return { op: 'create', object: lineObject(parentId, from, to, this.#kind === 'arrow') };
    }
    const rect = dragRect(a, b, { square: p.shift, fromCenter: p.alt });
    return rect[2] === 0 || rect[3] === 0 ? null : { op: 'addShape', parentId, kind: this.#kind, rect };
  }

  up(): void {
    const g = this.#end();
    if (!g) return;
    if (this.#live.open) this.#live.commit();
    else if (!g.started) {
      const [x, y] = g.toLocal(g.from);
      const add = this.#command(g.parentId, [x, y], [x + 100, this.#isLine ? y : y + 100], { shift: false, alt: false });
      g.created = add && (this.#core.apply([add])[0] ?? null);
    }
    if (g.created !== null) this.#ui.set({ selection: [g.created], tool: 'select' });
  }

  cancel(): void {
    this.#end();
    this.#live.cancel();
  }

  #end(): Gesture | null {
    const g = this.#g;
    this.#g = null;
    this.#guides = [];
    return g;
  }

  key(k: KeyIn): boolean {
    if (!this.#g || k.key !== 'Escape') return false;
    this.cancel();
    return true;
  }

  cursor(): string {
    return 'crosshair';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    drawGuides(ctx, this.#guides, camera);
  }
}
