import type { Pt2, Rect } from '../core/types';
import { handlePoints, type Box } from '../tools/handles';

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
  vertices.forEach(([x, y], i) => {
    const [vx, vy] = [Math.round(x) - VERTEX / 2, Math.round(y) - VERTEX / 2];
    ctx.fillStyle = i === 0 && closing ? ACCENT : '#ffffff';
    ctx.fillRect(vx, vy, VERTEX, VERTEX);
    ctx.strokeRect(vx + 0.5, vy + 0.5, VERTEX - 1, VERTEX - 1);
  });
}

/** Marquee: accent stroke + 10 % accent fill, screen space. */
export function drawMarquee(ctx: CanvasRenderingContext2D, [x, y, w, h]: Rect): void {
  ctx.fillStyle = 'rgba(13, 153, 255, 0.1)';
  ctx.fillRect(x, y, w, h);
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.strokeRect(x, y, w, h);
}
