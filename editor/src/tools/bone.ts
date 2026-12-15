import type { EditorCore } from '../core/editor-core';
import type { BoneInfo, Pt2, Rect } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { drawBoneShape, drawGuides } from '../viewport/overlay';
import { snapPoint, type Guide } from './snap';
import { DRAG, tolerance, type KeyIn, type PointerIn, type Tool } from './tool';

type BoneToolCore = Pick<EditorCore, 'apply' | 'artboard' | 'rig' | 'snapTargets'>;

const DEFAULT_BONE_LENGTH = 50;

interface Gesture {
  parentId: number;
  parentBone: BoneInfo | null;
  screen: Pt2;
  from: Pt2;
  to: Pt2;
  targets: Rect[];
  started: boolean;
}

function snapAngle(from: Pt2, to: Pt2, shift: boolean): Pt2 {
  if (!shift) return to;
  const dx = to[0] - from[0];
  const dy = to[1] - from[1];
  const len = Math.hypot(dx, dy);
  if (len === 0) return to;
  const snapped = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
  return [from[0] + Math.cos(snapped) * len, from[1] + Math.sin(snapped) * len];
}

function parentFrame(parent: BoneInfo): { origin: Pt2; angle: number; scale: number } {
  const dx = parent.tip[0] - parent.start[0];
  const dy = parent.tip[1] - parent.start[1];
  const dist = Math.hypot(dx, dy);
  const scale = parent.boneLength > 0 && dist > 0 ? dist / parent.boneLength : 1;
  const angle = dist > 0 ? Math.atan2(dy, dx) : parent.rotation;
  return { origin: parent.start, angle, scale };
}

/** Bone (`B`): click drops a 50-unit bone, drag sets boneLength & rotation, Esc returns to Select. */
export class BoneTool implements Tool {
  readonly #core: BoneToolCore;
  readonly #ui: Store<UiState>;
  #g: Gesture | null = null;
  #guides: Guide[] = [];

  constructor(core: BoneToolCore, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
  }

  down(p: PointerIn): void {
    if (this.#g) this.cancel();
    const board = this.#core.artboard();
    if (!board) return;
    const sel = this.#ui.get().selection;
    const parentBone = sel.length === 1
      ? this.#core.rig().bones.find((b) => b.id === sel[0]) ?? null
      : null;
    const targets = this.#core.snapTargets([]);
    const from = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), targets, p);
    this.#g = {
      parentId: parentBone ? parentBone.id : board.id,
      parentBone,
      screen: [p.x, p.y],
      from,
      to: from,
      targets,
      started: false,
    };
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
    const raw = this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), g.targets, p);
    g.to = snapAngle(g.from, raw, p.shift);
  }

  up(p: PointerIn): void {
    const g = this.#end();
    if (!g) return;
    const rawEnd = g.started ? this.#snap(toArtboard(this.#ui.get().camera, [p.x, p.y]), g.targets, p) : g.from;
    const end = g.started ? snapAngle(g.from, rawEnd, p.shift) : g.from;
    const dx = end[0] - g.from[0];
    const dy = end[1] - g.from[1];
    const worldLen = Math.hypot(dx, dy);

    let x = g.from[0];
    let y = g.from[1];
    let boneLength = DEFAULT_BONE_LENGTH;
    let rotation = 0;

    if (g.parentBone) {
      const f = parentFrame(g.parentBone);
      const rx = g.from[0] - f.origin[0];
      const ry = g.from[1] - f.origin[1];
      const cos = Math.cos(f.angle);
      const sin = Math.sin(f.angle);
      x = (rx * cos + ry * sin) / f.scale;
      y = (-rx * sin + ry * cos) / f.scale;
      if (g.started && worldLen >= 1) {
        boneLength = worldLen / f.scale;
        rotation = Math.atan2(dy, dx) - f.angle;
      }
    } else if (g.started && worldLen >= 1) {
      boneLength = worldLen;
      rotation = Math.atan2(dy, dx);
    }

    try {
      const [created] = this.#core.apply([
        { op: 'addBone', parentId: g.parentId, x, y, boneLength, rotation },
      ]);
      if (created !== undefined) this.#ui.set({ selection: [created] });
    } catch (e) {
      this.#ui.set({ status: e instanceof Error ? e.message : String(e) });
    }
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
    return 'crosshair';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    drawGuides(ctx, this.#guides, camera);
    const g = this.#g;
    if (!g || !g.started) return;
    drawBoneShape(ctx, toScreen(camera, g.from), toScreen(camera, g.to), true, true);
  }
}
