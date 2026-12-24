import { defaultRobotoBase64, preloadDefaultFont } from '../core/default-font';
import { myStyle } from '../core/my-style';
import type { EditorCore } from '../core/editor-core';
import type { Pt2, Rect } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { drawGuides } from '../viewport/overlay';
import { dragRect } from './shape';
import { snapPoint, type Guide } from './snap';
import { resolveCreationTarget, type CreationTarget } from './target';
import { DRAG, tolerance, type KeyIn, type PointerIn, type Tool } from './tool';

type TextToolCore = Pick<EditorCore, 'apply' | 'begin' | 'commit' | 'rollback' | 'fonts' | 'artboard' | 'snapTargets'> &
  Partial<Pick<EditorCore, 'tree' | 'path'>>;

interface Gesture {
  parentId: number;
  toLocal: CreationTarget['toLocal'];
  screen: Pt2;
  from: Pt2;
  to: Pt2;
  targets: Rect[];
  started: boolean;
  square: boolean;
  fromCenter: boolean;
}

/** Text (`T`): click drops an auto-sized Text node; drag creates a fixed-width/height Text box. */
export class TextTool implements Tool {
  readonly #core: TextToolCore;
  readonly #ui: Store<UiState>;
  readonly #defaultFont: () => string;
  #g: Gesture | null = null;
  #guides: Guide[] = [];

  constructor(core: TextToolCore, ui: Store<UiState>, defaultFont: () => string = defaultRobotoBase64) {
    this.#core = core;
    this.#ui = ui;
    this.#defaultFont = defaultFont;
    if (defaultFont === defaultRobotoBase64) void preloadDefaultFont();
  }

  down(p: PointerIn): void {
    if (this.#g) this.cancel();
    if (this.#defaultFont === defaultRobotoBase64) void preloadDefaultFont();
    const board = this.#core.artboard();
    if (!board) return;
    const target = resolveCreationTarget(this.#core, this.#ui.get().selection, board.id);
    const targets = this.#core.snapTargets([]);
    const from = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), targets, p);
    this.#g = { parentId: target.parentId, toLocal: target.toLocal, screen: [p.x, p.y], from, to: from, targets, started: false, square: p.shift, fromCenter: p.alt };
  }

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
    if (p.shift) {
      const axis = Math.abs(to[0] - g.from[0]) >= Math.abs(to[1] - g.from[1]) ? 'x' : 'y';
      this.#guides = this.#guides.filter((gd) => gd.axis === axis);
    }
    g.to = to;
    g.square = p.shift;
    g.fromCenter = p.alt;
  }

  up(p: PointerIn): void {
    const g = this.#end();
    if (!g) return;
    const fromL = g.toLocal(g.from);
    const endPt = g.started ? g.toLocal(this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), g.targets, p)) : fromL;
    const dragged = g.started ? dragRect(fromL, endPt, { square: p.shift, fromCenter: p.alt }) : null;
    const rect: Rect = dragged && (dragged[2] > 0 || dragged[3] > 0) && dragged.every(Number.isFinite)
      ? dragged
      : [fromL[0], fromL[1], 0, 0];

    const existingFonts = this.#core.fonts();
    let created: number | undefined;
    this.#core.begin();
    try {
      const fontId = existingFonts.length > 0
        ? existingFonts[0].id
        : this.#core.apply([{ op: 'addFont', ...(myStyle.get().font ?? { name: 'Roboto', bytes: this.#defaultFont() }) }])[0];
      created = this.#core.apply([{ op: 'addText', parentId: g.parentId, rect, fontId }])[0];
      this.#core.commit();
    } catch (e) {
      this.#core.rollback();
      this.#ui.set({ status: e instanceof Error ? e.message : String(e) });
      return;
    }
    if (created !== undefined) this.#ui.set({ selection: [created], tool: 'select' });
  }

  cancel(): void {
    this.#end();
  }

  #end(): Gesture | null {
    const g = this.#g;
    this.#g = null;
    this.#guides = [];
    return g;
  }

  key(k: KeyIn): boolean {
    if (k.key !== 'Escape') return false;
    if (this.#g) {
      this.cancel();
      return true;
    }
    this.#ui.set({ tool: 'select' });
    return true;
  }

  cursor(): string {
    return 'text';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    drawGuides(ctx, this.#guides, camera);
    const g = this.#g;
    if (!g || !g.started) return;
    const [x, y, w, h] = dragRect(g.from, g.to, { square: g.square, fromCenter: g.fromCenter });
    const [sx0, sy0] = toScreen(camera, [x, y]);
    const [sx1, sy1] = toScreen(camera, [x + w, y + h]);
    ctx.save();
    ctx.lineWidth = 1;
    ctx.strokeStyle = '#0d99ff';
    ctx.setLineDash([4, 3]);
    ctx.strokeRect(sx0 + 0.5, sy0 + 0.5, Math.max(0, sx1 - sx0), Math.max(0, sy1 - sy0));
    ctx.restore();
  }
}
