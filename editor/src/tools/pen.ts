import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import type { Pt2, VertexIn } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { drawPen } from '../viewport/overlay';
import { resolveCreationTarget, type CreationTarget } from './target';
import { DRAG, type KeyIn, type PointerIn, type Tool } from './tool';

type Core = Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'artboard'> &
  Partial<Pick<EditorCore, 'tree' | 'path'>>;

const CLOSE = 6; // screen px around the first vertex

interface Session {
  parentId: number;
  toLocal: CreationTarget['toLocal'];
  vertices: VertexIn[]; // parent local space
  created: number | null; // the Shape of the last apply
}

/**
 * Pen (Call 15): click adds a corner, drag pulls mirrored handles, clicking the first vertex closes.
 * The whole path is one transaction, re-applied from the start on every change; Enter/Esc or `finish()` end it.
 */
export class PenTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #live: LiveEdit; // the path's transaction
  #s: Session | null = null;
  #drag: { screen: Pt2; moved: boolean } | null = null; // pulls the last vertex's handles
  #hover: Pt2 | null = null; // screen

  constructor(core: Core, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
    this.#live = new LiveEdit(core);
  }

  /** `rollback(); begin(); apply([addPath{…all vertices}])`, only once there is a path to show. */
  #preview(closed = false): void {
    const s = this.#s;
    if (!s) return;
    s.created = null; // rolled back with the transaction
    if (s.vertices.length < 2) return this.#live.cancel();
    const add = { op: 'addPath', parentId: s.parentId, vertices: s.vertices, closed } as const;
    s.created = this.#live.change(() => [add], 'preview')[0] ?? null;
  }

  /** `p` (screen) is within CLOSE px of vertex `i` (negative counts from the end). */
  #near(p: Pt2, i: number): boolean {
    const v = this.#s?.vertices.at(i);
    if (!v) return false;
    const [vx, vy] = toScreen(this.#ui.get().camera, [v.x, v.y]);
    return Math.hypot(p[0] - vx, p[1] - vy) <= CLOSE;
  }

  #nearFirst(p: Pt2): boolean {
    return (this.#s?.vertices.length ?? 0) >= 2 && this.#near(p, 0);
  }

  down(p: PointerIn): void {
    this.#drag = null;
    this.#hover = [p.x, p.y];
    if (this.#nearFirst([p.x, p.y])) {
      this.#preview(true);
      return this.finish();
    }
    if (this.#near([p.x, p.y], -1)) return; // a double-click or re-click on the last vertex adds no duplicate
    if (!this.#s) {
      const board = this.#core.artboard();
      if (!board) return;
      const target = resolveCreationTarget(this.#core, this.#ui.get().selection, board.id);
      this.#s = { parentId: target.parentId, toLocal: target.toLocal, vertices: [], created: null };
    }
    const [x, y] = this.#s.toLocal(toArtboard(this.#ui.get().camera, [p.x, p.y]));
    this.#s.vertices.push({ x, y });
    this.#drag = { screen: [p.x, p.y], moved: false };
    this.#preview();
  }

  move(p: PointerIn): void {
    this.#hover = [p.x, p.y];
    const d = this.#drag;
    const v = this.#s?.vertices.at(-1);
    if (!d || !v || !this.#s) return;
    if (!d.moved && Math.hypot(p.x - d.screen[0], p.y - d.screen[1]) < DRAG) return;
    d.moved = true;
    const [ax, ay] = this.#s.toLocal(toArtboard(this.#ui.get().camera, [p.x, p.y]));
    const [dx, dy] = [ax - v.x, ay - v.y];
    this.#s?.vertices.splice(-1, 1, { x: v.x, y: v.y, inX: -dx, inY: -dy, outX: dx, outY: dy });
    this.#preview();
  }

  up(): void {
    this.#drag = null;
  }

  /** Ends only the current drag: the session goes on. */
  cancel(): void {
    this.#drag = null;
  }

  /** Commits a path of ≥ 2 vertices and selects it; a shorter session creates nothing. Back to Move unless the tool already changed. */
  finish(): void {
    const s = this.#s;
    this.#s = null;
    this.#drag = null;
    if (!s) return;
    const id = this.#live.open ? s.created : null;
    if (id !== null) this.#live.commit();
    else this.#live.cancel();
    const tool = this.#ui.get().tool === 'pen' ? { tool: 'select' as const } : {};
    this.#ui.set(id === null ? tool : { selection: [id], ...tool });
  }

  key(k: KeyIn): boolean {
    if (!this.#s || (k.key !== 'Enter' && k.key !== 'Escape')) return false;
    this.finish();
    return true;
  }

  cursor(): string {
    return 'crosshair';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    const s = this.#s;
    if (!s || s.vertices.length === 0) return;
    const last = s.vertices[s.vertices.length - 1];
    const at = (x: number, y: number) => toScreen(camera, [last.x + x, last.y + y]);
    drawPen(ctx, {
      vertices: s.vertices.map((v) => toScreen(camera, [v.x, v.y])),
      handles: last.outX === undefined ? [] : [at(last.inX ?? 0, last.inY ?? 0), at(last.outX, last.outY ?? 0)],
      hover: this.#drag ? null : this.#hover,
      closing: this.#hover !== null && this.#nearFirst(this.#hover),
    });
  }
}
