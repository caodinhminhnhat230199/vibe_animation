import type { BoneInfo, ConstraintInfo, MotionPathInfo, Pt2, Rect } from '../core/types';
import type { Camera } from '../store/ui';
import { handlePoints, type Box } from '../tools/handles';
import type { Guide, SpacingLine } from '../tools/snap';
import { toScreen } from './camera';

const ACCENT = '#0d99ff';
const HANDLE = 7; // px

/** Selection box (1 px accent) with 8 white handles, screen space. */
export function drawSelection(ctx: CanvasRenderingContext2D, box: Box): void {
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.beginPath();
  box.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
  ctx.closePath();
  ctx.stroke();
  ctx.fillStyle = '#ffffff';
  for (const [x, y] of Object.values(handlePoints(box))) {
    // Centered on the pixel grid so the 1 px border stays crisp.
    const [hx, hy] = [Math.round(x) - HANDLE / 2, Math.round(y) - HANDLE / 2];
    ctx.fillRect(hx, hy, HANDLE, HANDLE);
    ctx.strokeRect(hx, hy, HANDLE, HANDLE);
  }
}

const VERTEX = 6; // px
const DOT = 2.5; // px radius: 5 px handle dots

/**
 * Pen session, screen space: 1 px rubber band from the last vertex to `hover`, the last vertex's handles
 * (accent lines, 5 px dots), then the vertices as 6 px white squares, the first filled accent when `closing`.
 */
export function drawPen(
  ctx: CanvasRenderingContext2D,
  { vertices, handles, hover, closing }: { vertices: Pt2[]; handles: Pt2[]; hover: Pt2 | null; closing: boolean },
): void {
  const last = vertices[vertices.length - 1];
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.fillStyle = ACCENT;
  ctx.beginPath();
  for (const end of hover ? [hover, ...handles] : handles) {
    ctx.moveTo(last[0], last[1]);
    ctx.lineTo(end[0], end[1]);
  }
  ctx.stroke();
  for (const [x, y] of handles) {
    ctx.beginPath();
    ctx.arc(x, y, DOT, 0, 2 * Math.PI);
    ctx.fill();
  }
  vertices.forEach((v, i) => drawVertex(ctx, v, i === 0 && closing));
}

/** A 6 px vertex square, white or filled accent, on the pixel grid. */
function drawVertex(ctx: CanvasRenderingContext2D, [x, y]: Pt2, filled: boolean): void {
  const [vx, vy] = [Math.round(x) - VERTEX / 2, Math.round(y) - VERTEX / 2];
  ctx.fillStyle = filled ? ACCENT : '#ffffff';
  ctx.fillRect(vx, vy, VERTEX, VERTEX);
  ctx.strokeRect(vx + 0.5, vy + 0.5, VERTEX - 1, VERTEX - 1);
}

/** Path edit mode, screen space: handles as accent lines with 5 px dots, then the anchors (`selected` filled accent). */
export function drawVertices(
  ctx: CanvasRenderingContext2D,
  { anchors, handles, selected }: { anchors: Pt2[]; handles: [Pt2, Pt2][]; selected: number },
): void {
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.fillStyle = ACCENT;
  ctx.beginPath();
  for (const [[ax, ay], [hx, hy]] of handles) {
    ctx.moveTo(ax, ay);
    ctx.lineTo(hx, hy);
  }
  ctx.stroke();
  for (const [, [x, y]] of handles) {
    ctx.beginPath();
    ctx.arc(x, y, DOT, 0, 2 * Math.PI);
    ctx.fill();
  }
  anchors.forEach((a, i) => drawVertex(ctx, a, i === selected));
}

/** Marquee: accent stroke + 10 % accent fill, screen space. */
export function drawMarquee(ctx: CanvasRenderingContext2D, [x, y, w, h]: Rect): void {
  ctx.fillStyle = 'rgba(13, 153, 255, 0.1)';
  ctx.fillRect(x, y, w, h);
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.strokeRect(x, y, w, h);
}

/** Snap guides: 1 px `#f24822` lines, screen space, on the pixel grid. */
export function drawGuides(ctx: CanvasRenderingContext2D, guides: Guide[], camera: Camera): void {
  if (guides.length === 0) return;
  ctx.lineWidth = 1;
  ctx.strokeStyle = '#f24822';
  ctx.beginPath();
  for (const g of guides) {
    const v = g.axis === 'x';
    const [a, b] = ([[g.at, g.from], [g.at, g.to]] as Pt2[]).map((q) => toScreen(camera, v ? q : [q[1], q[0]]));
    const c = Math.round(v ? a[0] : a[1]) + 0.5; // crisp across the line
    ctx.moveTo(v ? c : a[0], v ? a[1] : c);
    ctx.lineTo(v ? c : b[0], v ? b[1] : c);
  }
  ctx.stroke();
}

/** Single bone tapered diamond + joint circles, screen space. */
export function drawBoneShape(
  ctx: CanvasRenderingContext2D,
  [ax, ay]: Pt2,
  [bx, by]: Pt2,
  selected: boolean,
  dashed = false,
): void {
  const dx = bx - ax;
  const dy = by - ay;
  const len = Math.hypot(dx, dy);
  ctx.save();
  ctx.lineWidth = selected ? 1.75 : 1.25;
  ctx.strokeStyle = selected ? ACCENT : '#cbd5e1';
  ctx.fillStyle = selected ? 'rgba(13, 153, 255, 0.35)' : 'rgba(203, 213, 225, 0.22)';
  if (dashed) ctx.setLineDash([4, 3]);
  if (len > 2) {
    const ux = dx / len;
    const uy = dy / len;
    const w = Math.min(6, Math.max(3, len * 0.12));
    const kx = ax + ux * Math.min(len * 0.2, 14);
    const ky = ay + uy * Math.min(len * 0.2, 14);
    const nx = -uy * w;
    const ny = ux * w;
    ctx.beginPath();
    ctx.moveTo(ax, ay);
    ctx.lineTo(kx + nx, ky + ny);
    ctx.lineTo(bx, by);
    ctx.lineTo(kx - nx, ky - ny);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }
  ctx.setLineDash([]);
  ctx.fillStyle = '#ffffff';
  for (const [jx, jy, r] of [[ax, ay, 3.5], [bx, by, 2.5]] as const) {
    ctx.beginPath();
    ctx.arc(jx, jy, r, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}

/** Skeleton overlay rendered on top of the artboard in Design and Animate modes. */
export function drawBones(
  ctx: CanvasRenderingContext2D,
  bones: readonly BoneInfo[],
  selection: readonly number[],
  camera: Camera,
): void {
  if (bones.length === 0) return;
  const sel = new Set(selection);
  for (const b of bones) {
    drawBoneShape(ctx, toScreen(camera, b.start), toScreen(camera, b.tip), sel.has(b.id));
  }
}

/** Dashed target links rendered for constraints whose constrained node or target is selected. */
export function drawConstraints(
  ctx: CanvasRenderingContext2D,
  constraints: readonly ConstraintInfo[],
  selection: readonly number[],
  camera: Camera,
): void {
  if (constraints.length === 0 || selection.length === 0) return;
  const sel = new Set(selection);
  const active = constraints.filter((c) => sel.has(c.parentId) || sel.has(c.targetId));
  if (active.length === 0) return;
  ctx.save();
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  for (const c of active) {
    const [px, py] = toScreen(camera, c.parentPos);
    const [tx, ty] = toScreen(camera, c.targetPos);
    ctx.setLineDash([4, 4]);
    ctx.beginPath();
    ctx.moveTo(px, py);
    ctx.lineTo(tx, ty);
    ctx.stroke();

    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.arc(tx, ty, 4, 0, 2 * Math.PI);
    ctx.moveTo(tx - 6, ty);
    ctx.lineTo(tx + 6, ty);
    ctx.moveTo(tx, ty - 6);
    ctx.lineTo(tx, ty + 6);
    ctx.stroke();

    if (c.type === 'ik' && c.polePos) {
      const [kx, ky] = toScreen(camera, c.polePos);
      ctx.save();
      ctx.strokeStyle = '#fbbf24';
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo((px + tx) * 0.5, (py + ty) * 0.5);
      ctx.lineTo(kx, ky);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.moveTo(kx, ky - 5);
      ctx.lineTo(kx + 5, ky);
      ctx.lineTo(kx, ky + 5);
      ctx.lineTo(kx - 5, ky);
      ctx.closePath();
      ctx.stroke();
      ctx.restore();
    }

    if (c.type === 'distance' && c.distance > 0) {
      ctx.save();
      ctx.strokeStyle = 'rgba(13, 153, 255, 0.45)';
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.arc(tx, ty, c.distance * camera.zoom, 0, 2 * Math.PI);
      ctx.stroke();
      ctx.restore();
    }
  }
  ctx.restore();
}

const RULER_SIZE = 18;

/** Top & left artboard rulers in screen space. */
export function drawRulers(ctx: CanvasRenderingContext2D, width: number, height: number, camera: Camera): void {
  if (width <= RULER_SIZE || height <= RULER_SIZE) return;
  const rawStep = 50 / Math.max(camera.zoom, 1e-3);
  const mag = 10 ** Math.floor(Math.log10(Math.max(1, rawStep)));
  const step = rawStep / mag <= 1 ? mag : rawStep / mag <= 2 ? 2 * mag : rawStep / mag <= 5 ? 5 * mag : 10 * mag;

  ctx.save();
  ctx.fillStyle = '#252525';
  ctx.fillRect(0, 0, width, RULER_SIZE);
  ctx.fillRect(0, 0, RULER_SIZE, height);
  ctx.strokeStyle = '#444444';
  ctx.fillStyle = '#999999';
  ctx.font = '9px Inter, system-ui, sans-serif';
  ctx.lineWidth = 1;

  const startX = Math.floor((-camera.x / camera.zoom) / step) * step;
  const endX = (width - camera.x) / camera.zoom;
  ctx.beginPath();
  for (let x = startX; x <= endX; x += step) {
    const sx = Math.round(camera.x + x * camera.zoom) + 0.5;
    if (sx < RULER_SIZE) continue;
    ctx.moveTo(sx, RULER_SIZE - 6);
    ctx.lineTo(sx, RULER_SIZE);
    ctx.fillText(String(Math.round(x)), sx + 2, 10);
  }
  const startY = Math.floor((-camera.y / camera.zoom) / step) * step;
  const endY = (height - camera.y) / camera.zoom;
  for (let y = startY; y <= endY; y += step) {
    const sy = Math.round(camera.y + y * camera.zoom) + 0.5;
    if (sy < RULER_SIZE) continue;
    ctx.moveTo(RULER_SIZE - 6, sy);
    ctx.lineTo(RULER_SIZE, sy);
    ctx.fillText(String(Math.round(y)), 2, sy - 2);
  }
  ctx.stroke();
  ctx.restore();
}

/** 1 px artboard grid overlay shown when Pixel Grid is enabled at high zoom (>= 400%). */
export function drawPixelGrid(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  camera: Camera,
): void {
  if (camera.zoom < 4) return;
  ctx.save();
  ctx.lineWidth = 1;
  ctx.strokeStyle = 'rgba(128, 128, 128, 0.2)';
  ctx.beginPath();
  const x0 = Math.floor(-camera.x / camera.zoom);
  const x1 = Math.ceil((width - camera.x) / camera.zoom);
  for (let x = x0; x <= x1; x++) {
    const sx = Math.round(camera.x + x * camera.zoom) + 0.5;
    ctx.moveTo(sx, 0);
    ctx.lineTo(sx, height);
  }
  const y0 = Math.floor(-camera.y / camera.zoom);
  const y1 = Math.ceil((height - camera.y) / camera.zoom);
  for (let y = y0; y <= y1; y++) {
    const sy = Math.round(camera.y + y * camera.zoom) + 0.5;
    ctx.moveTo(0, sy);
    ctx.lineTo(width, sy);
  }
  ctx.stroke();
  ctx.restore();
}

/** Smart spacing distance measurements (Alt-hover), screen space. */
export function drawSpacingGuides(ctx: CanvasRenderingContext2D, lines: readonly SpacingLine[], camera: Camera): void {
  if (lines.length === 0) return;
  ctx.save();
  ctx.lineWidth = 1;
  ctx.strokeStyle = '#f24822';
  ctx.fillStyle = '#f24822';
  ctx.font = '10px Inter, system-ui, sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  for (const s of lines) {
    const a = toScreen(camera, s.axis === 'x' ? [s.from, s.at] : [s.at, s.from]);
    const b = toScreen(camera, s.axis === 'x' ? [s.to, s.at] : [s.at, s.to]);
    ctx.beginPath();
    ctx.moveTo(a[0], a[1]);
    ctx.lineTo(b[0], b[1]);
    if (s.axis === 'x') {
      ctx.moveTo(a[0], a[1] - 3);
      ctx.lineTo(a[0], a[1] + 3);
      ctx.moveTo(b[0], b[1] - 3);
      ctx.lineTo(b[0], b[1] + 3);
    } else {
      ctx.moveTo(a[0] - 3, a[1]);
      ctx.lineTo(a[0] + 3, a[1]);
      ctx.moveTo(b[0] - 3, b[1]);
      ctx.lineTo(b[0] + 3, b[1]);
    }
    ctx.stroke();
    const label = String(Math.round(s.distance));
    const mx = (a[0] + b[0]) / 2;
    const my = (a[1] + b[1]) / 2;
    const tw = Math.max(18, label.length * 6 + 6);
    ctx.fillStyle = '#f24822';
    ctx.fillRect(mx - tw / 2, my - 7, tw, 14);
    ctx.fillStyle = '#ffffff';
    ctx.fillText(label, mx, my);
  }
  ctx.restore();
}

/** Draws a node's sampled artboard trajectory and spatial keyframe nodes in screen space. */
export function drawMotionPath(ctx: CanvasRenderingContext2D, path: MotionPathInfo | null, camera: Camera): void {
  if (!path || path.samples.length < 2) return;
  ctx.save();
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = ACCENT;
  ctx.setLineDash([4, 3]);
  ctx.beginPath();
  path.samples.forEach((s, i) => {
    const [sx, sy] = toScreen(camera, [s.x, s.y]);
    if (i === 0) ctx.moveTo(sx, sy);
    else ctx.lineTo(sx, sy);
  });
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.fillStyle = 'rgba(13, 153, 255, 0.55)';
  for (const s of path.samples) {
    const [sx, sy] = toScreen(camera, [s.x, s.y]);
    ctx.beginPath();
    ctx.arc(sx, sy, 2, 0, 2 * Math.PI);
    ctx.fill();
  }
  for (const k of path.keyframes) {
    const [kx, ky] = toScreen(camera, [k.x, k.y]);
    ctx.fillStyle = '#ffffff';
    ctx.strokeStyle = ACCENT;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(kx, ky, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}
