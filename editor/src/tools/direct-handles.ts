import type { Command, Matrix, PaintInfo, Pt2, ShapeInfo } from '../core/types';
import type { Camera } from '../store/ui';
import { toScreen } from '../viewport/camera';
import { invert, mapPoint, multiply } from './handles';

export interface GradientGizmo {
  kind: 'linear' | 'radial';
  paintId: number;
  world: Matrix;
  inv: Matrix;
  a: Pt2; // start (linear) or center (radial), in artboard space
  b: Pt2; // end (linear) or radius edge (radial), in artboard space
}

export interface RadiusGizmo {
  geomId: number;
  world: Matrix;
  inv: Matrix;
  box: [number, number, number, number]; // local x0, y0, x1, y1
  radius: number;
  maxRadius: number;
  at: Pt2; // artboard space
}

export interface PivotGizmo {
  nodeId: number;
  world: Matrix;
  inv: Matrix;
  at: Pt2; // current origin in artboard space
  x: number;
  y: number;
  originX: number;
  originY: number;
  rotation: number;
  scaleX: number;
  scaleY: number;
}

export interface BoneTipGizmo {
  boneId: number;
  start: Pt2;
  tip: Pt2;
  parentInv: Matrix;
}

export function boneParentInv(
  boneWorld: Matrix,
  p: { x: number; y: number; originX: number; originY: number; rotation: number; scaleX: number; scaleY: number },
): Matrix | null {
  const invWorld = invert(boneWorld);
  if (!invWorld) return null;
  const c = Math.cos(p.rotation);
  const s = Math.sin(p.rotation);
  const trs: Matrix = [c * p.scaleX, s * p.scaleX, -s * p.scaleY, c * p.scaleY, p.x, p.y];
  const local = p.originX !== 0 || p.originY !== 0 ? multiply(trs, [1, 0, 0, 1, -p.originX, -p.originY]) : trs;
  return multiply(local, invWorld);
}

export interface DirectGizmos {
  gradient: GradientGizmo | null;
  radius: RadiusGizmo | null;
  pivot: PivotGizmo | null;
  boneTip: BoneTipGizmo | null;
}

export type DirectDrag =
  | { kind: 'gradient'; gizmo: GradientGizmo; end: 'a' | 'b' }
  | { kind: 'radius'; gizmo: RadiusGizmo }
  | { kind: 'pivot'; gizmo: PivotGizmo }
  | { kind: 'boneTip'; gizmo: BoneTipGizmo };

const PICK_PX = 7;

/** Finds the first linear or radial gradient paint on a Shape's fills or strokes. */
function firstGradient(shape: ShapeInfo): Extract<PaintInfo, { type: 'LinearGradient' | 'RadialGradient' }> | null {
  for (const f of shape.fills) {
    if (f.paint && (f.paint.type === 'LinearGradient' || f.paint.type === 'RadialGradient')) return f.paint;
  }
  for (const s of shape.strokes) {
    if (s.paint && (s.paint.type === 'LinearGradient' || s.paint.type === 'RadialGradient')) return s.paint;
  }
  return null;
}

/** Builds direct-manipulation gizmos for a single selected Shape/Node. */
export function buildDirectGizmos(opts: {
  id: number;
  world: Matrix | null;
  shape: ShapeInfo | null;
  cornerRadius: number | null;
  nodeProps: { x: number; y: number; originX: number; originY: number; rotation: number; scaleX: number; scaleY: number } | null;
  boneTip?: BoneTipGizmo | null;
}): DirectGizmos {
  const { id, world, shape, cornerRadius, nodeProps, boneTip = null } = opts;
  const inv = world ? invert(world) : null;
  if (!world || !inv) return { gradient: null, radius: null, pivot: null, boneTip };

  let gradient: GradientGizmo | null = null;
  if (shape) {
    const g = firstGradient(shape);
    if (g?.type === 'LinearGradient') {
      gradient = {
        kind: 'linear',
        paintId: g.id,
        world,
        inv,
        a: mapPoint(world, [g.startX, g.startY]),
        b: mapPoint(world, [g.endX, g.endY]),
      };
    } else if (g?.type === 'RadialGradient') {
      gradient = {
        kind: 'radial',
        paintId: g.id,
        world,
        inv,
        a: mapPoint(world, [g.centerX, g.centerY]),
        b: mapPoint(world, [g.centerX + g.radius, g.centerY]),
      };
    }
  }

  let radius: RadiusGizmo | null = null;
  if (shape?.box && shape.geometry.length === 1 && shape.geometry[0].type === 'Rect' && cornerRadius !== null) {
    const [x0, y0, x1, y1] = shape.box;
    const maxRadius = Math.max(0, Math.min(x1 - x0, y1 - y0) / 2);
    const inset = Math.min(maxRadius, Math.max(8, cornerRadius));
    radius = {
      geomId: shape.geometry[0].id,
      world,
      inv,
      box: shape.box,
      radius: cornerRadius,
      maxRadius,
      at: mapPoint(world, [x0 + inset, y0 + inset]),
    };
  }

  let pivot: PivotGizmo | null = null;
  if (nodeProps) {
    pivot = {
      nodeId: id,
      world,
      inv,
      at: mapPoint(world, [0, 0]),
      ...nodeProps,
    };
  }

  return { gradient, radius, pivot, boneTip };
}

/** Picks a direct gizmo handle near artboard point `a`. Pivot is picked only when `alt` is held so moving stays primary. */
export function pickDirectHandle(gizmos: DirectGizmos, a: Pt2, zoom: number, alt: boolean): DirectDrag | null {
  const tol = PICK_PX / zoom;
  if (gizmos.gradient) {
    if (Math.hypot(a[0] - gizmos.gradient.a[0], a[1] - gizmos.gradient.a[1]) <= tol) {
      return { kind: 'gradient', gizmo: gizmos.gradient, end: 'a' };
    }
    if (Math.hypot(a[0] - gizmos.gradient.b[0], a[1] - gizmos.gradient.b[1]) <= tol) {
      return { kind: 'gradient', gizmo: gizmos.gradient, end: 'b' };
    }
  }
  if (gizmos.radius && Math.hypot(a[0] - gizmos.radius.at[0], a[1] - gizmos.radius.at[1]) <= tol) {
    return { kind: 'radius', gizmo: gizmos.radius };
  }
  if (gizmos.boneTip && Math.hypot(a[0] - gizmos.boneTip.tip[0], a[1] - gizmos.boneTip.tip[1]) <= tol * 1.4) {
    return { kind: 'boneTip', gizmo: gizmos.boneTip };
  }
  if (alt && gizmos.pivot && Math.hypot(a[0] - gizmos.pivot.at[0], a[1] - gizmos.pivot.at[1]) <= tol * 1.4) {
    return { kind: 'pivot', gizmo: gizmos.pivot };
  }
  return null;
}

/** Computes the exact atomic commands for dragging a direct handle to artboard point `to`. */
export function directDragCommands(drag: DirectDrag, to: Pt2): Command[] {
  if (drag.kind === 'gradient') {
    const local = mapPoint(drag.gizmo.inv, to);
    if (!local.every(Number.isFinite)) return [];
    if (drag.gizmo.kind === 'linear') {
      return drag.end === 'a'
        ? [
            { op: 'set', id: drag.gizmo.paintId, key: 'startX', value: local[0] },
            { op: 'set', id: drag.gizmo.paintId, key: 'startY', value: local[1] },
          ]
        : [
            { op: 'set', id: drag.gizmo.paintId, key: 'endX', value: local[0] },
            { op: 'set', id: drag.gizmo.paintId, key: 'endY', value: local[1] },
          ];
    }
    if (drag.end === 'a') {
      return [
        { op: 'set', id: drag.gizmo.paintId, key: 'centerX', value: local[0] },
        { op: 'set', id: drag.gizmo.paintId, key: 'centerY', value: local[1] },
      ];
    }
    const center = mapPoint(drag.gizmo.inv, drag.gizmo.a);
    const radius = Math.max(0.01, Math.hypot(local[0] - center[0], local[1] - center[1]));
    return [{ op: 'set', id: drag.gizmo.paintId, key: 'radius', value: radius }];
  }

  if (drag.kind === 'radius') {
    const local = mapPoint(drag.gizmo.inv, to);
    const [x0, y0] = drag.gizmo.box;
    const raw = Math.min(local[0] - x0, local[1] - y0);
    const r = Math.max(0, Math.min(drag.gizmo.maxRadius, Math.round(raw * 10) / 10));
    return [{ op: 'set', id: drag.gizmo.geomId, key: 'cornerRadius', value: r }];
  }

  if (drag.kind === 'boneTip') {
    const localStart = mapPoint(drag.gizmo.parentInv, drag.gizmo.start);
    const localTo = mapPoint(drag.gizmo.parentInv, to);
    if (!localStart.every(Number.isFinite) || !localTo.every(Number.isFinite)) return [];
    const dx = localTo[0] - localStart[0];
    const dy = localTo[1] - localStart[1];
    const boneLength = Math.max(4, Math.hypot(dx, dy));
    const rotation = Math.atan2(dy, dx);
    return [
      { op: 'set', id: drag.gizmo.boneId, key: 'boneLength', value: boneLength },
      { op: 'set', id: drag.gizmo.boneId, key: 'rotation', value: rotation },
    ];
  }

  // Pivot drag: move originX/originY by local delta and compensate x/y so the node stays stationary in world space.
  const localDelta = mapPoint(drag.gizmo.inv, to); // relative to old origin (0, 0) in local space
  if (!localDelta.every(Number.isFinite)) return [];
  const dxLocal = localDelta[0];
  const dyLocal = localDelta[1];
  const nextOriginX = drag.gizmo.originX + dxLocal;
  const nextOriginY = drag.gizmo.originY + dyLocal;
  const cos = Math.cos(drag.gizmo.rotation);
  const sin = Math.sin(drag.gizmo.rotation);
  const sx = drag.gizmo.scaleX * dxLocal;
  const sy = drag.gizmo.scaleY * dyLocal;
  const nextX = drag.gizmo.x + cos * sx - sin * sy;
  const nextY = drag.gizmo.y + sin * sx + cos * sy;
  return [
    { op: 'set', id: drag.gizmo.nodeId, key: 'originX', value: nextOriginX },
    { op: 'set', id: drag.gizmo.nodeId, key: 'originY', value: nextOriginY },
    { op: 'set', id: drag.gizmo.nodeId, key: 'x', value: nextX },
    { op: 'set', id: drag.gizmo.nodeId, key: 'y', value: nextY },
  ];
}

/** Draws gradient bar/handles, corner radius dot, and pivot crosshair in screen space. */
export function drawDirectGizmos(ctx: CanvasRenderingContext2D, gizmos: DirectGizmos, camera: Camera): void {
  ctx.save();
  if (gizmos.gradient) {
    const a = toScreen(camera, gizmos.gradient.a);
    const b = toScreen(camera, gizmos.gradient.b);
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(a[0], a[1]);
    ctx.lineTo(b[0], b[1]);
    ctx.stroke();
    ctx.strokeStyle = '#0d99ff';
    ctx.lineWidth = 1;
    ctx.stroke();
    for (const pt of [a, b]) {
      ctx.beginPath();
      ctx.arc(pt[0], pt[1], 5, 0, Math.PI * 2);
      ctx.fillStyle = '#ffffff';
      ctx.fill();
      ctx.strokeStyle = '#0d99ff';
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
  }
  if (gizmos.radius) {
    const p = toScreen(camera, gizmos.radius.at);
    ctx.beginPath();
    ctx.arc(p[0], p[1], 4, 0, Math.PI * 2);
    ctx.fillStyle = '#ffffff';
    ctx.fill();
    ctx.strokeStyle = '#0d99ff';
    ctx.lineWidth = 1.5;
    ctx.stroke();
  }
  if (gizmos.pivot) {
    const [px, py] = toScreen(camera, gizmos.pivot.at);
    ctx.strokeStyle = '#ff8a00';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.arc(px, py, 4, 0, Math.PI * 2);
    ctx.moveTo(px - 6, py);
    ctx.lineTo(px + 6, py);
    ctx.moveTo(px, py - 6);
    ctx.lineTo(px, py + 6);
    ctx.stroke();
  }
  if (gizmos.boneTip) {
    const [tx, ty] = toScreen(camera, gizmos.boneTip.tip);
    ctx.beginPath();
    ctx.arc(tx, ty, 5, 0, Math.PI * 2);
    ctx.fillStyle = '#0d99ff';
    ctx.fill();
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 1.5;
    ctx.stroke();
  }
  ctx.restore();
}
