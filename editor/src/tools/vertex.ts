import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import { EditorError, type Command, type Matrix, type PathInfo, type Pt2, type VertexInfo } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { drawVertices } from '../viewport/overlay';
import { invert, mapPoint, sub } from './handles';
import { DRAG, type KeyIn, type PointerIn, type Tool } from './tool';

type Core = Pick<EditorCore, 'path' | 'apply' | 'begin' | 'commit' | 'rollback' | 'revision'>;

const PICK = 6; // screen px

/** An anchor or a handle end of a vertex, in screen space; `anchor` is its vertex's anchor. */
interface Point { vertex: VertexInfo; part: 'anchor' | 'in' | 'out'; at: Pt2; anchor: Pt2 }

interface Drag {
  point: Point;
  inv: Matrix | null; // artboard → shape-local; null: the shape cannot be dragged
  screen: Pt2; // pointer-down
  from: Pt2; // pointer-down, artboard
  started: boolean;
}

const set = (id: number, values: Record<string, number>): Command[] =>
  Object.entries(values).map(([key, value]) => ({ op: 'set', id, key, value }));

/**
 * Path edit mode (Call 16) on `ui.editing`: drag anchors and the handles of cubic vertices, ⌥ breaks the mirror,
 * ⌫/Delete removes the selected anchor. Each drag is one transaction (P2a Call 13). Enter, Esc or an empty press leave.
 */
export class VertexTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #live: LiveEdit;
  #d: Drag | null = null;
  #selected: { shape: number; vertex: number } | null = null; // tool-local, valid for that Shape only
  #cache: { revision: number; id: number; info: PathInfo | null } | null = null; // hover moves do not re-query

  constructor(core: Core, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
    this.#live = new LiveEdit(core);
  }

  /** The selected anchor's vertex id, when it belongs to the Shape being edited. */
  #vertex(): number | null {
    const s = this.#selected;
    return s && s.shape === this.#ui.get().editing ? s.vertex : null;
  }

  #info(): PathInfo | null {
    const id = this.#ui.get().editing;
    if (id === null) return null;
    const { revision } = this.#core;
    if (this.#cache?.revision === revision && this.#cache.id === id) return this.#cache.info;
    let info: PathInfo | null = null;
    try {
      info = this.#core.path(id);
    } catch (e) {
      if (!(e instanceof EditorError)) throw e; // else gone or no longer a Shape
    }
    this.#cache = { revision, id, info };
    return info;
  }

  /** Handles first (they win ties), then anchors. Zero-length handles are not shown: they would hide their anchor. */
  #points(info: PathInfo | null, camera: Camera): { handles: Point[]; anchors: Point[] } {
    const handles: Point[] = [];
    const anchors: Point[] = [];
    const world = info?.world;
    if (!world) return { handles, anchors };
    const at = (x: number, y: number) => toScreen(camera, mapPoint(world, [x, y]));
    for (const { vertices } of info.paths) {
      for (const v of vertices) {
        const anchor = at(v.x, v.y);
        anchors.push({ vertex: v, part: 'anchor', at: anchor, anchor });
        if (!v.cubic) continue;
        if (v.inX !== 0 || v.inY !== 0) handles.push({ vertex: v, part: 'in', at: at(v.x + v.inX, v.y + v.inY), anchor });
        if (v.outX !== 0 || v.outY !== 0) handles.push({ vertex: v, part: 'out', at: at(v.x + v.outX, v.y + v.outY), anchor });
      }
    }
    return { handles, anchors };
  }

  #pick(p: Pt2, info: PathInfo | null): Point | null {
    const { handles, anchors } = this.#points(info, this.#ui.get().camera);
    for (const list of [handles, anchors]) {
      let best: Point | null = null;
      let bestD = PICK;
      for (const q of list) {
        const d = Math.hypot(q.at[0] - p[0], q.at[1] - p[1]);
        if (d < bestD || (!best && d === bestD)) [best, bestD] = [q, d];
      }
      if (best) return best;
    }
    return null;
  }

  down(p: PointerIn): void {
    if (this.#d) this.cancel(); // a drag that never saw its pointer-up
    const info = this.#info();
    const point = this.#pick([p.x, p.y], info);
    if (!point) {
      this.#selected = null;
      return this.#ui.set({ editing: null });
    }
    const shape = this.#ui.get().editing;
    if (point.part === 'anchor' && shape !== null) this.#selected = { shape, vertex: point.vertex.id };
    const inv = info?.world ? invert(info.world) : null;
    this.#d = { point, inv, screen: [p.x, p.y], from: toArtboard(this.#ui.get().camera, [p.x, p.y]), started: false };
  }

  /** The vertex's new properties for the pointer at artboard point `to`. */
  #commands(d: Drag, to: Pt2, alt: boolean): Command[] {
    const inv = d.inv as Matrix;
    const { vertex: v, part } = d.point;
    const [dx, dy] = sub(to, d.from);
    const [lx, ly] = [inv[0] * dx + inv[2] * dy, inv[1] * dx + inv[3] * dy]; // the delta in shape-local space
    if (part === 'anchor') return set(v.id, { x: v.x + lx, y: v.y + ly });
    const [hx, hy] = part === 'out' ? [v.outX + lx, v.outY + ly] : [v.inX + lx, v.inY + ly];
    const other = part === 'out' ? 'in' : 'out';
    return set(v.id, { [`${part}X`]: hx, [`${part}Y`]: hy, ...(!alt && { [`${other}X`]: -hx, [`${other}Y`]: -hy }) });
  }

  move(p: PointerIn): void {
    const d = this.#d;
    if (!d?.inv) return;
    if (!d.started && Math.hypot(p.x - d.screen[0], p.y - d.screen[1]) < DRAG) return;
    d.started = true;
    const cmds = this.#commands(d, toArtboard(this.#ui.get().camera, [p.x, p.y]), p.alt);
    if (!cmds.every((c) => c.op === 'set' && Number.isFinite(c.value))) return; // keep the last valid pose
    this.#live.drag(cmds);
  }

  up(): void {
    this.#d = null;
    this.#live.commit();
  }

  cancel(): void {
    this.#d = null;
    this.#live.cancel();
  }

  /**
   * Deletes the selected anchor. A subpath left with fewer than 2 vertices is deleted; the Shape goes with its last
   * subpath.
   */
  #delete(): void {
    const id = this.#ui.get().editing;
    const vertex = this.#vertex();
    this.#selected = null;
    const paths = this.#info()?.paths ?? [];
    const path = paths.find((q) => q.vertices.some((v) => v.id === vertex));
    if (id === null || vertex === null || !path) return;
    try {
      if (path.vertices.length > 2) return void this.#core.apply([{ op: 'delete', id: vertex }]);
      if (paths.length > 1) return void this.#core.apply([{ op: 'delete', id: path.id }]);
      this.#core.apply([{ op: 'delete', id }]);
      this.#ui.set({ editing: null, selection: [] });
    } catch (e) {
      if (!(e instanceof EditorError)) throw e;
      this.#ui.set({ status: e.message }); // the document is unchanged
    }
  }

  /** Converts the selected vertex (or `vertexId`) between straight and smooth mirrored cubic handles. */
  toggleVertexMode(vertexId?: number): boolean {
    const targetId = vertexId ?? this.#vertex();
    if (targetId === null) return false;
    const info = this.#info();
    const path = info?.paths.find((p) => p.vertices.some((v) => v.id === targetId));
    if (!path) return false;
    const idx = path.vertices.findIndex((v) => v.id === targetId);
    const v = path.vertices[idx];
    let cmds: Command[];
    if (v.cubic) {
      cmds = [
        { op: 'set', id: v.id, key: 'vertexKind', value: 'straight' },
        { op: 'set', id: v.id, key: 'inX', value: 0 },
        { op: 'set', id: v.id, key: 'inY', value: 0 },
        { op: 'set', id: v.id, key: 'outX', value: 0 },
        { op: 'set', id: v.id, key: 'outY', value: 0 },
      ];
    } else {
      const n = path.vertices.length;
      const prev = path.vertices[(idx - 1 + n) % n];
      const next = path.vertices[(idx + 1) % n];
      let tx = (next.x - prev.x) * 0.2;
      let ty = (next.y - prev.y) * 0.2;
      if (Math.hypot(tx, ty) < 4) [tx, ty] = [20, 0];
      cmds = [
        { op: 'set', id: v.id, key: 'vertexKind', value: 'cubic' },
        { op: 'set', id: v.id, key: 'inX', value: -tx },
        { op: 'set', id: v.id, key: 'inY', value: -ty },
        { op: 'set', id: v.id, key: 'outX', value: tx },
        { op: 'set', id: v.id, key: 'outY', value: ty },
      ];
    }
    try {
      this.#core.apply(cmds);
      return true;
    } catch (e) {
      if (!(e instanceof EditorError)) throw e;
      this.#ui.set({ status: e.message });
      return false;
    }
  }

  dblclick(p: PointerIn): void {
    const point = this.#pick([p.x, p.y], this.#info());
    if (point?.part === 'anchor') {
      const shape = this.#ui.get().editing;
      if (shape !== null) this.#selected = { shape, vertex: point.vertex.id };
      this.toggleVertexMode(point.vertex.id);
    }
  }

  key(k: KeyIn): boolean {
    if (this.#d) {
      if (k.key !== 'Escape') return false;
      this.cancel();
      return true;
    }
    if (k.key === 'Enter' || k.key === 'Escape') {
      this.#ui.set({ editing: null });
      return true;
    }
    const lower = k.key.toLowerCase();
    if (lower === 'c' && !k.mod && !k.alt && !k.shift && this.#vertex() !== null) {
      return this.toggleVertexMode();
    }
    if ((lower !== 'backspace' && lower !== 'delete') || k.mod || k.alt || k.shift) return false;
    this.#delete();
    return true; // also with no anchor selected: ⌫ never deletes the Shape being edited
  }

  cursor(p: PointerIn): string {
    return this.#d?.started || this.#pick([p.x, p.y], this.#info()) ? 'move' : 'default';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    const { handles, anchors } = this.#points(this.#info(), camera);
    const selected = this.#vertex();
    drawVertices(ctx, {
      anchors: anchors.map((a) => a.at),
      handles: handles.map((h) => [h.anchor, h.at] as [Pt2, Pt2]),
      selected: anchors.findIndex((a) => a.vertex.id === selected),
    });
  }
}
