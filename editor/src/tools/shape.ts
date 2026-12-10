import type { EditorCore } from '../core/editor-core';
import type { Pt2, Rect, ShapeKind } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard } from '../viewport/camera';
import { drawGuides } from '../viewport/overlay';
import { snapPoint, type Guide } from './snap';
import type { KeyIn, PointerIn, Tool } from './tool';

type Core = Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'artboard' | 'snapTargets'>;

interface Gesture {
  parentId: number;
  screen: Pt2; // pointer-down, screen
  from: Pt2; // pointer-down, artboard
  targets: Rect[]; // snap targets, read at pointer-down
  started: boolean; // moved past the 3 px threshold
  open: boolean; // a drag transaction is open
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

/**
 * Rectangle/Ellipse/Polygon/Star: drag draws the box as one transaction (Call 13), a click drops a 100 × 100 shape.
 * A drag whose box ends with zero area creates nothing.
 */
export class ShapeTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #kind: ShapeKind;
  #g: Gesture | null = null;
  #guides: Guide[] = [];

  constructor(core: Core, ui: Store<UiState>, kind: ShapeKind) {
    this.#core = core;
    this.#ui = ui;
    this.#kind = kind;
  }

  #add(g: Gesture, rect: Rect): void {
    g.created = this.#core.apply([{ op: 'addShape', parentId: g.parentId, kind: this.#kind, rect }])[0] ?? null;
  }

  down(p: PointerIn): void {
    if (this.#g) this.cancel(); // a gesture that never saw its pointer-up
    const board = this.#core.artboard();
    if (!board) return;
    const targets = this.#core.snapTargets([]);
    const from = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), targets, p);
    this.#g = { parentId: board.id, screen: [p.x, p.y], from, targets, started: false, open: false, created: null };
  }

  /** The point snapped to the targets or the pixel grid (Call 14), unless ⌘/Ctrl is held; sets the guides. */
  #snap(a: Pt2, targets: Rect[], p: PointerIn): Pt2 {
    if (p.mod) {
      this.#guides = [];
      return a;
    }
    const s = snapPoint(a, targets, 4 / this.#ui.get().camera.zoom);
    this.#guides = s.guides;
    return s.p;
  }

  move(p: PointerIn): void {
    const g = this.#g;
    if (!g) return;
    if (!g.started && Math.hypot(p.x - g.screen[0], p.y - g.screen[1]) < 3) return;
    g.started = true;
    const to = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), g.targets, p);
    const rect = dragRect(g.from, to, { square: p.shift, fromCenter: p.alt });
    if (!rect.every(Number.isFinite)) return; // keep the last valid box
    if (g.open) this.#core.rollback();
    g.open = false;
    g.created = null; // rolled back with it
    if (rect[2] === 0 || rect[3] === 0) return; // a zero-area box creates nothing
    this.#core.begin();
    g.open = true;
    this.#add(g, rect);
  }

  up(): void {
    const g = this.#end();
    if (!g) return;
    if (g.open) this.#core.commit();
    else if (!g.started) this.#add(g, [g.from[0], g.from[1], 100, 100]);
    if (g.created !== null) this.#ui.set({ selection: [g.created], tool: 'select' });
  }

  cancel(): void {
    if (this.#end()?.open) this.#core.rollback();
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
