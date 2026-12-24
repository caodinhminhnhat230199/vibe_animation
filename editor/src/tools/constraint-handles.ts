import type { ConstraintInfo, Pt2 } from '../core/types';
import type { Camera } from '../store/ui';
import { toScreen } from '../viewport/camera';

/** A handle for one number of a constraint, in artboard space. */
export type ConstraintGizmo = { id: number; value: number } & (
  /** On the ring around the target, on the far side from the node. */
  | { key: 'distance'; center: Pt2; dir: Pt2 }
  /** On an arm from the node's origin that turns with the node. */
  | { key: 'offsetAngle'; center: Pt2; angle: number }
  /** On the path: `points` are the artboard positions of the offsets `i / (points.length - 1)`. */
  | { key: 'pathOffset'; points: Pt2[] }
);
/** `last` and `turned` follow the pointer, so an angle or a closed path can go round more than once. */
export interface ConstraintDrag { gizmo: ConstraintGizmo; last: number; turned: number }

const PICK_PX = 8;
const ARM_PX = 56;

/** The handles of `nodeId`'s constraints. `rotation` is the node's turn on the artboard; `pathOf` samples a target path. */
export function constraintGizmos(
  constraints: readonly ConstraintInfo[], nodeId: number, rotation: number, pathOf: (id: number) => Pt2[],
): ConstraintGizmo[] {
  return constraints.filter((c) => c.parentId === nodeId).flatMap((c): ConstraintGizmo[] => {
    const arm = (value: number): ConstraintGizmo =>
      ({ id: c.id, key: 'offsetAngle', value, center: c.parentPos, angle: rotation - Math.PI / 2 }); // up from the node
    if (c.type === 'rotation') return [arm(c.offsetAngle)];
    if (c.type === 'distance') {
      const [dx, dy] = [c.targetPos[0] - c.parentPos[0], c.targetPos[1] - c.parentPos[1]];
      const d = Math.hypot(dx, dy);
      return [{ id: c.id, key: 'distance', value: c.distance, center: c.targetPos, dir: d > 1e-6 ? [dx / d, dy / d] : [1, 0] }];
    }
    if (c.type !== 'followPath') return [];
    const points = pathOf(c.targetId);
    return [
      ...(points.length > 1 ? [{ id: c.id, key: 'pathOffset' as const, value: c.pathOffset, points }] : []),
      ...(c.orient ? [arm(c.offsetAngle)] : []),
    ];
  });
}

const closed = (points: Pt2[]) => {
  const [a, b] = [points[0]!, points.at(-1)!];
  return Math.hypot(a[0] - b[0], a[1] - b[1]) < 1e-3;
};

/** Where the handle sits at this zoom. */
export function handleAt(g: ConstraintGizmo, zoom: number): Pt2 {
  if (g.key === 'distance') return [g.center[0] + g.dir[0] * g.value, g.center[1] + g.dir[1] * g.value];
  if (g.key === 'offsetAngle') {
    return [g.center[0] + (Math.cos(g.angle) * ARM_PX) / zoom, g.center[1] + (Math.sin(g.angle) * ARM_PX) / zoom];
  }
  const t = closed(g.points) ? g.value - Math.floor(g.value) : Math.min(1, Math.max(0, g.value));
  const at = t * (g.points.length - 1);
  const i = Math.min(g.points.length - 2, Math.floor(at));
  const [a, b] = [g.points[i]!, g.points[i + 1]!];
  return [a[0] + (b[0] - a[0]) * (at - i), a[1] + (b[1] - a[1]) * (at - i)];
}

/** The offset of the point of the path nearest to `p`. */
function nearestOffset(points: Pt2[], p: Pt2): number {
  let best = { d: Infinity, at: 0 };
  for (let i = 0; i + 1 < points.length; i++) {
    const [a, b] = [points[i]!, points[i + 1]!];
    const [vx, vy] = [b[0] - a[0], b[1] - a[1]];
    const len2 = vx * vx + vy * vy;
    const u = len2 > 0 ? Math.min(1, Math.max(0, ((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / len2)) : 0;
    const d = Math.hypot(p[0] - a[0] - vx * u, p[1] - a[1] - vy * u);
    if (d < best.d) best = { d, at: i + u };
  }
  return best.at / (points.length - 1);
}

const angleTo = (center: Pt2, p: Pt2) => Math.atan2(p[1] - center[1], p[0] - center[0]);
const where = (g: ConstraintGizmo, p: Pt2): number =>
  (g.key === 'offsetAngle' ? angleTo(g.center, p) : g.key === 'pathOffset' ? nearestOffset(g.points, p) : 0);

/** The handle at artboard point `p`, held for a drag. */
export function pickConstraint(gizmos: readonly ConstraintGizmo[], p: Pt2, zoom: number): ConstraintDrag | null {
  const gizmo = gizmos.find((g) => {
    const at = handleAt(g, zoom);
    return Math.hypot(p[0] - at[0], p[1] - at[1]) <= PICK_PX / zoom;
  });
  return gizmo ? { gizmo, last: where(gizmo, p), turned: 0 } : null;
}

const round = (v: number, by: number) => Math.round(v * by) / by;

/** Moves the drag to `p` and returns the constraint's new number. */
export function dragConstraint(drag: ConstraintDrag, p: Pt2): number {
  const g = drag.gizmo;
  if (g.key === 'distance') return round(Math.hypot(p[0] - g.center[0], p[1] - g.center[1]), 10);
  const now = where(g, p);
  if (g.key === 'pathOffset' && !closed(g.points)) return round(now, 1000);
  const turn = g.key === 'offsetAngle' ? 2 * Math.PI : 1;
  const step = now - drag.last;
  drag.turned += step - Math.round(step / turn) * turn; // the short way round
  drag.last = now;
  return round(g.value + drag.turned, 1000);
}

/** A white diamond per handle; an angle shows its arm. */
export function drawConstraintGizmos(ctx: CanvasRenderingContext2D, gizmos: readonly ConstraintGizmo[], camera: Camera): void {
  if (gizmos.length === 0) return;
  ctx.save();
  ctx.strokeStyle = '#0d99ff';
  ctx.fillStyle = '#ffffff';
  ctx.lineWidth = 1.5;
  for (const g of gizmos) {
    const [x, y] = toScreen(camera, handleAt(g, camera.zoom));
    if (g.key === 'offsetAngle') {
      const [cx, cy] = toScreen(camera, g.center);
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(x, y);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.moveTo(x, y - 6);
    ctx.lineTo(x + 6, y);
    ctx.lineTo(x, y + 6);
    ctx.lineTo(x - 6, y);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}
