import type { EditorCore } from '../core/editor-core';
import { LiveEdit } from '../core/live';
import { EditorError, type Pt2, type Rect } from '../core/types';
import type { Store } from '../store/store';
import type { Camera, UiState } from '../store/ui';
import { toArtboard, toScreen } from '../viewport/camera';
import { drawGuides, drawMarquee, drawSelection, drawSpacingGuides } from '../viewport/overlay';
import {
  boneParentInv,
  buildDirectGizmos,
  directDragCommands,
  drawDirectGizmos,
  pickDirectHandle,
  type BoneTipGizmo,
  type DirectDrag,
  type DirectGizmos,
} from './direct-handles';
import { constraintGizmos, dragConstraint, drawConstraintGizmos, pickConstraint, type ConstraintDrag, type ConstraintGizmo } from './constraint-handles';
import { handlePoints, insideBox, pickHandle, resizeMatrix, rotateAbout, translate, type Box, type Handle } from './handles';
import { MotionPathHandles, type MotionPathCore, type PathGrab } from './motion-path';
import { computeSmartSpacing, SNAP_EPS, snapBox, snapPoint, type Guide, type SpacingLine } from './snap';
import { DRAG, tolerance, type KeyIn, type PointerIn, type Tool } from './tool';

type Core = Pick<EditorCore, 'hitTest' | 'inRect' | 'bounds' | 'path' | 'snapTargets' | 'apply' | 'begin' | 'commit' | 'rollback'> &
  Partial<Pick<EditorCore, 'shape' | 'props' | 'rig' | 'pathSamples' | 'revision'>> & MotionPathCore;

type Drag =
  | { kind: 'move'; ids: number[] }
  | { kind: 'resize'; ids: number[]; box: Box; handle: Handle }
  | { kind: 'rotate'; ids: number[]; box: Box; handle: Handle; center: Pt2; prevAngle: number; accum: number }
  | { kind: 'direct'; drag: DirectDrag }
  | { kind: 'constraint'; drag: ConstraintDrag }
  | { kind: 'motionKey'; grab: PathGrab }
  | { kind: 'marquee'; base: number[]; before: number[] }; // before: the selection at pointer-down, restored by cancel

interface Gesture {
  drag: Drag;
  screen: Pt2; // pointer-down, screen
  from: Pt2; // pointer-down, artboard
  started: boolean; // moved past the 3 px threshold
  narrow: boolean; // a plain press inside a multi-selection's box: a click narrows to the object under it
  toggle?: number; // a ⇧-press on a selected object: deselected on a click, kept for a drag
  snap?: { targets: Rect[]; start: Rect | null }; // read once when a move or resize drag starts
}

const NUDGE = new Map<string, Pt2>([['ArrowLeft', [-1, 0]], ['ArrowRight', [1, 0]], ['ArrowUp', [0, -1]], ['ArrowDown', [0, 1]]]);
const RESIZE_CURSOR: Record<Handle, string> = {
  nw: 'nwse-resize', se: 'nwse-resize', ne: 'nesw-resize', sw: 'nesw-resize', n: 'ns-resize', s: 'ns-resize', e: 'ew-resize', w: 'ew-resize',
};
const cursorOf = (d: Drag) => (d.kind === 'move' ? 'move' : d.kind === 'resize' ? RESIZE_CURSOR[d.handle] : d.kind === 'rotate' ? 'grab' : d.kind === 'marquee' ? 'default' : 'pointer');

/** Figma's Move tool: select, marquee, and move/resize/rotate drags as one transaction (Call 13). */
export class SelectTool implements Tool {
  readonly #core: Core;
  readonly #ui: Store<UiState>;
  readonly #live: LiveEdit;
  readonly #motion: MotionPathHandles;
  #g: Gesture | null = null;
  #marquee: Rect | null = null;
  #guides: Guide[] = [];
  #spacing: SpacingLine[] = [];
  #rigged: { revision: number; id: number; gizmos: ConstraintGizmo[] } | null = null;

  constructor(core: Core, ui: Store<UiState>) {
    this.#core = core;
    this.#ui = ui;
    this.#live = new LiveEdit(core);
    this.#motion = new MotionPathHandles(core, ui);
  }

  /** Screen rect of the marquee being dragged. */
  get marquee(): Rect | null {
    return this.#marquee;
  }

  #box(): Box | null {
    const sel = this.#ui.get().selection;
    return sel.length > 0 ? (this.#core.bounds(sel)?.obb.corners ?? null) : null;
  }

  #lockedSet(): Set<number> {
    return new Set(this.#ui.get().locked ?? []);
  }

  #directGizmos(): DirectGizmos | null {
    const sel = this.#ui.get().selection;
    if (sel.length !== 1 || !this.#core.shape || !this.#core.props) return null;
    const id = sel[0];
    if (this.#lockedSet().has(id)) return null;
    try {
      const p = this.#core.props([id]);
      const numVal = (k: string, def: number) => (typeof p[k]?.value === 'number' ? (p[k].value as number) : def);
      const isShape = 'blendMode' in p && !('align' in p) && !('boneLength' in p);
      const shape = isShape ? this.#core.shape(id) : null;
      const world = isShape ? this.#core.path(id).world : null;
      let cornerRadius: number | null = null;
      if (shape && shape.geometry.length === 1 && shape.geometry[0].type === 'Rect') {
        const gp = this.#core.props([shape.geometry[0].id]);
        cornerRadius = typeof gp.cornerRadius?.value === 'number' ? (gp.cornerRadius.value as number) : 0;
      }
      const nodeProps = 'x' in p && 'y' in p
        ? {
            x: numVal('x', 0),
            y: numVal('y', 0),
            originX: numVal('originX', 0),
            originY: numVal('originY', 0),
            rotation: numVal('rotation', 0),
            scaleX: numVal('scaleX', 1),
            scaleY: numVal('scaleY', 1),
          }
        : null;
      const isBone = 'boneLength' in p;
      let boneTip: BoneTipGizmo | null = null;
      if (isBone && nodeProps && this.#core.rig) {
        const rig = this.#core.rig();
        const b = rig.bones.find((bn) => bn.id === id);
        if (b) {
          const parentInv = boneParentInv(b.world, nodeProps);
          if (parentInv) boneTip = { boneId: id, start: b.start, tip: b.tip, parentInv };
        }
      }
      return buildDirectGizmos({
        id,
        world: world ?? (isBone && boneTip ? boneTip.parentInv : null),
        shape,
        cornerRadius,
        nodeProps,
        boneTip,
      });
    } catch {
      return null;
    }
  }

  /** Handles for the numbers of the selected node's constraints, read again when the document or the pose changes. */
  #constraints(): ConstraintGizmo[] {
    const { selection, playing, viewOptions } = this.#ui.get();
    const id = selection[0];
    const { rig: readRig, pathSamples, revision } = this.#core;
    if (selection.length !== 1 || playing || viewOptions?.showConstraints === false || !readRig || !pathSamples
      || this.#lockedSet().has(id)) return [];
    if (revision !== undefined && this.#rigged?.revision === revision && this.#rigged.id === id) return this.#rigged.gizmos;
    const rig = readRig.call(this.#core);
    let gizmos: ConstraintGizmo[] = [];
    if (rig.constraints.some((c) => c.parentId === id)) {
      const bone = rig.bones.find((b) => b.id === id);
      const rotation = bone ? Math.atan2(bone.tip[1] - bone.start[1], bone.tip[0] - bone.start[0]) : this.#core.bounds([id])?.obb.rotation ?? 0;
      gizmos = constraintGizmos(rig.constraints, id, rotation, (shape) => pathSamples.call(this.#core, shape));
    }
    if (revision !== undefined) this.#rigged = { revision, id, gizmos };
    return gizmos;
  }

  /** What a press at artboard point `a` grabs on the selection box. */
  #grab(a: Pt2, zoom: number, alt = false): Drag | null {
    const held = alt ? null : pickConstraint(this.#constraints(), a, zoom);
    if (held) return { kind: 'constraint', drag: held };
    const box = this.#box();
    // Inside the box a press moves the layer, so only the keys themselves can be grabbed there.
    const key = alt ? null : this.#motion.pick(a, zoom, box !== null && insideBox(box, a));
    if (key) return { kind: 'motionKey', grab: key };
    if (!box) return null;
    const ids = this.#ui.get().selection;
    const locked = this.#lockedSet();
    if (ids.some((id) => locked.has(id))) return null;
    const gizmos = this.#directGizmos();
    if (gizmos) {
      const direct = pickDirectHandle(gizmos, a, zoom, alt);
      if (direct) return { kind: 'direct', drag: direct };
    }
    const h = pickHandle(box, a, zoom);
    if (h?.kind === 'rotate') {
      const center: Pt2 = [(box[0][0] + box[2][0]) / 2, (box[0][1] + box[2][1]) / 2];
      return {
        kind: 'rotate',
        ids,
        box,
        handle: h.handle,
        center,
        prevAngle: Math.atan2(a[1] - center[1], a[0] - center[0]),
        accum: 0,
      };
    }
    if (h) return { kind: 'resize', ids, box, handle: h.handle };
    return insideBox(box, a) ? { kind: 'move', ids } : null;
  }

  /** Press on a hit chain `[leaf, …, top-level]`: top-level, or the leaf with mod; shift adds. Returns a selected id ⇧ pressed. */
  #pick(hit: number[], p: PointerIn): number | undefined {
    const id = hit[p.mod ? 0 : hit.length - 1];
    const sel = this.#ui.get().selection;
    if (sel.includes(id)) return p.shift ? id : undefined; // the toggle waits for the pointer-up: a ⇧-drag moves it
    this.#ui.set({ selection: p.shift ? [...sel, id] : [id] });
  }

  down(p: PointerIn): void {
    if (this.#g) this.cancel(); // a gesture that never saw its pointer-up
    const { camera, selection } = this.#ui.get();
    const a = toArtboard(camera, [p.x, p.y]);
    let drag = this.#grab(a, camera.zoom, p.alt);
    let toggle: number | undefined;
    const narrow = drag?.kind === 'move' && !p.shift && !p.mod && selection.length > 1;
    // Shift/mod inside the box still reach the object under the pointer (toggle, deep select).
    if (!drag || (drag.kind === 'move' && (p.shift || p.mod))) {
      const locked = this.#lockedSet();
      const rawHit = this.#core.hitTest(a[0], a[1], tolerance(camera.zoom));
      const hit = rawHit && !rawHit.some((id) => locked.has(id)) ? rawHit : null;
      if (hit) {
        toggle = this.#pick(hit, p);
        drag = { kind: 'move', ids: this.#ui.get().selection };
      } else if (!drag) {
        drag = { kind: 'marquee', base: p.shift ? selection : [], before: selection };
        if (!p.shift) this.#ui.set({ selection: [] });
      }
    }
    this.#g = { drag, screen: [p.x, p.y], from: a, started: false, narrow, toggle };
  }

  move(p: PointerIn): void {
    const g = this.#g;
    if (!g) {
      this.#updateSpacing(p);
      return;
    }
    this.#spacing = [];
    if (!g.started && Math.hypot(p.x - g.screen[0], p.y - g.screen[1]) < DRAG) return;
    const d = g.drag;
    if (!g.started && (d.kind === 'move' || d.kind === 'resize')) {
      g.snap = { targets: this.#core.snapTargets(d.ids), start: this.#core.bounds(d.ids)?.aabb ?? null };
    }
    g.started = true;
    const { camera } = this.#ui.get();
    let to = toArtboard(camera, [p.x, p.y]);
    if (d.kind === 'marquee') return this.#marqueeTo(g.from, to, p, camera, d.base);
    if (d.kind === 'motionKey') return this.#motion.drag(d.grab, [to[0] - g.from[0], to[1] - g.from[1]]);
    if (d.kind === 'constraint') {
      const { id, key } = d.drag.gizmo;
      return this.#live.drag([{ op: 'set', id, key, value: dragConstraint(d.drag, to) }]);
    }
    if (d.kind === 'direct') {
      const cmds = directDragCommands(d.drag, to);
      if (cmds.length > 0) this.#live.drag(cmds);
      return;
    }
    let [dx, dy] = [to[0] - g.from[0], to[1] - g.from[1]];
    const lock = !p.shift ? null : Math.abs(dx) < Math.abs(dy) ? 'x' : 'y'; // the axis ⇧ holds still
    if (lock) [dx, dy] = lock === 'x' ? [0, dy] : [dx, 0];
    this.#guides = [];
    const snap = p.mod ? undefined : g.snap;
    const t = tolerance(camera.zoom);
    let from = g.from;
    let matrix: [number, number, number, number, number, number];
    if (d.kind === 'move' && snap?.start) {
      const [x, y, w, h] = snap.start;
      const s = snapBox([x + dx, y + dy, w, h], snap.targets, t, lock);
      dx += s.dx;
      dy += s.dy;
      this.#guides = s.guides;
      matrix = translate(dx, dy);
    } else if (d.kind === 'move') {
      matrix = translate(dx, dy);
    } else if (d.kind === 'resize') {
      // The grabbed handle moves by the pointer's delta, so the box edge (not the pointer) is what snaps.
      from = handlePoints(d.box)[d.handle];
      to = [from[0] + to[0] - g.from[0], from[1] + to[1] - g.from[1]];
      const edgeOnly: Guide['axis'] | null = d.handle === 'e' || d.handle === 'w' ? 'x' : d.handle === 'n' || d.handle === 's' ? 'y' : null;
      const axisAligned =
        Math.abs(d.box[0][1] - d.box[1][1]) < SNAP_EPS &&
        Math.abs(d.box[0][0] - d.box[3][0]) < SNAP_EPS;
      let candidateGuides: Guide[] = [];
      if (snap && axisAligned) {
        const snapLock: Guide['axis'] | null = edgeOnly === 'x' ? 'y' : edgeOnly === 'y' ? 'x' : null;
        const s = snapPoint(to, snap.targets, t, snapLock);
        to = s.p;
        candidateGuides = s.guides;
      }
      matrix = resizeMatrix(d.box, d.handle, from, to, { proportional: p.shift, fromCenter: p.alt });
      if (candidateGuides.length > 0 && matrix.every(Number.isFinite)) {
        // Only keep guides where the final transformed handle actually landed on the target line.
        const landedX = matrix[0] * from[0] + matrix[2] * from[1] + matrix[4];
        const landedY = matrix[1] * from[0] + matrix[3] * from[1] + matrix[5];
        this.#guides = candidateGuides.filter((gd) => {
          if (edgeOnly && gd.axis !== edgeOnly) return false;
          const actual = gd.axis === 'x' ? landedX : landedY;
          return Math.abs(actual - gd.at) <= SNAP_EPS * 10;
        });
      }
    } else {
      const curAngle = Math.atan2(to[1] - d.center[1], to[0] - d.center[0]);
      const stepDelta = Math.atan2(Math.sin(curAngle - d.prevAngle), Math.cos(curAngle - d.prevAngle));
      d.prevAngle = curAngle;
      d.accum += stepDelta;
      let total = d.accum;
      if (p.shift) {
        const r0 = Math.atan2(d.box[1][1] - d.box[0][1], d.box[1][0] - d.box[0][0]);
        const snapStep = Math.PI / 12;
        total = Math.round((r0 + total) / snapStep) * snapStep - r0;
      }
      const steps = Math.max(1, Math.ceil(Math.abs(total) / (Math.PI * 0.6)));
      const subMatrix = rotateAbout(d.center, total / steps);
      if (!subMatrix.every(Number.isFinite)) return;
      this.#live.drag(Array.from({ length: steps }, () => ({ op: 'transform' as const, ids: d.ids, matrix: subMatrix })));
      return;
    }
    if (!matrix.every(Number.isFinite)) return; // keep the last valid pose
    this.#live.drag([{ op: 'transform', ids: d.ids, matrix }]);
  }

  #updateSpacing(p: PointerIn): void {
    const { camera, selection } = this.#ui.get();
    if (!p.alt || selection.length === 0) {
      this.#spacing = [];
      return;
    }
    const selBounds = this.#core.bounds(selection)?.aabb;
    if (!selBounds) {
      this.#spacing = [];
      return;
    }
    const a = toArtboard(camera, [p.x, p.y]);
    const hit = this.#core.hitTest(a[0], a[1], tolerance(camera.zoom));
    const hovered = hit?.find((id) => !selection.includes(id));
    let targetRect: Rect | null = hovered !== undefined ? (this.#core.bounds([hovered])?.aabb ?? null) : null;
    if (!targetRect) {
      const targets = this.#core.snapTargets(selection);
      targetRect = targets[0] ?? null; // artboard fallback
    }
    this.#spacing = targetRect ? computeSmartSpacing(selBounds, targetRect) : [];
  }

  #marqueeTo(from: Pt2, to: Pt2, p: PointerIn, camera: Camera, base: number[]): void {
    const s = toScreen(camera, from); // the start stays on its artboard point if the camera moves
    this.#marquee = [Math.min(s[0], p.x), Math.min(s[1], p.y), Math.abs(p.x - s[0]), Math.abs(p.y - s[1])];
    const locked = this.#lockedSet();
    const found = this.#core
      .inRect([Math.min(from[0], to[0]), Math.min(from[1], to[1]), Math.abs(to[0] - from[0]), Math.abs(to[1] - from[1])])
      .filter((id) => !locked.has(id));
    this.#ui.set({ selection: [...base, ...found.filter((id) => !base.includes(id))] });
  }

  /** Ends the gesture and returns it. */
  #end(): Gesture | null {
    const g = this.#g;
    this.#g = null;
    this.#marquee = null;
    this.#guides = [];
    this.#spacing = [];
    return g;
  }

  up(): void {
    const g = this.#end();
    this.#live.commit();
    this.#motion.commit();
    if (!g || g.started) return;
    if (g.drag.kind === 'motionKey') return this.#ui.set({ time: g.drag.grab.time }); // a click goes to the key
    const { camera, selection } = this.#ui.get();
    if (g.toggle !== undefined) this.#ui.set({ selection: selection.filter((id) => id !== g.toggle) });
    if (!g.narrow) return;
    // The deepest node of the chain in the selection: nested multi-selections narrow too.
    const hit = this.#core.hitTest(g.from[0], g.from[1], tolerance(camera.zoom))?.find((id) => selection.includes(id));
    if (hit !== undefined) this.#ui.set({ selection: [hit] });
  }

  /** One level deeper in the hit chain `[leaf, …, top-level]`; on a selected leaf with paths, path edit mode. */
  dblclick(p: PointerIn): void {
    const { camera, selection } = this.#ui.get();
    const a = toArtboard(camera, [p.x, p.y]);
    const locked = this.#lockedSet();
    const rawHit = this.#core.hitTest(a[0], a[1], tolerance(camera.zoom));
    const hit = rawHit && !rawHit.some((id) => locked.has(id)) ? rawHit : null;
    if (!hit) return;
    const k = hit.findIndex((id, i) => i > 0 && selection.includes(id));
    if (k > 0) return this.#ui.set({ selection: [hit[k - 1]] });
    if (selection.length !== 1 || selection[0] !== hit[0]) return;
    try {
      if (this.#core.path(hit[0]).paths.length > 0) this.#ui.set({ editing: hit[0] });
    } catch (e) {
      if (!(e instanceof EditorError)) throw e; // notShape (an Image): nothing to edit
    }
  }

  /** Rolls a drag back; a marquee restores the selection from before pointer-down. */
  cancel(): void {
    const g = this.#end();
    this.#live.cancel();
    this.#motion.cancel();
    if (g?.drag.kind === 'marquee') this.#ui.set({ selection: g.drag.before });
  }

  key(k: KeyIn): boolean {
    if (this.#g) {
      if (k.key !== 'Escape') return false;
      this.cancel();
      return true;
    }
    const sel = this.#ui.get().selection;
    if (sel.length === 0) return false;
    if (k.key === 'Escape') {
      this.#ui.set({ selection: [] });
      return true;
    }
    const n = NUDGE.get(k.key);
    if (!n) return false;
    const locked = this.#lockedSet();
    if (sel.some((id) => locked.has(id))) return true;
    const step = k.shift ? 10 : 1;
    try {
      this.#core.apply([{ op: 'transform', ids: sel, matrix: translate(n[0] * step, n[1] * step) }]);
    } catch (e) {
      if (!(e instanceof EditorError)) throw e;
      this.#ui.set({ status: e.message }); // the document is unchanged
    }
    return true;
  }

  cursor(p: PointerIn): string {
    if (this.#g) return cursorOf(this.#g.drag);
    const { camera } = this.#ui.get();
    const d = this.#grab(toArtboard(camera, [p.x, p.y]), camera.zoom, p.alt);
    return d ? cursorOf(d) : 'default';
  }

  overlay(ctx: CanvasRenderingContext2D, camera: Camera): void {
    const box = this.#box();
    if (box) drawSelection(ctx, box.map((c) => toScreen(camera, c)) as Box);
    const gizmos = this.#directGizmos();
    if (gizmos) drawDirectGizmos(ctx, gizmos, camera);
    drawConstraintGizmos(ctx, this.#constraints(), camera);
    if (this.#marquee) drawMarquee(ctx, this.#marquee);
    drawGuides(ctx, this.#guides, camera);
    drawSpacingGuides(ctx, this.#spacing, camera);
  }
}
