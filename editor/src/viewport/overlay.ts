import type { Rect } from '../core/types';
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

/** Marquee: accent stroke + 10 % accent fill, screen space. */
export function drawMarquee(ctx: CanvasRenderingContext2D, [x, y, w, h]: Rect): void {
  ctx.fillStyle = 'rgba(13, 153, 255, 0.1)';
  ctx.fillRect(x, y, w, h);
  ctx.lineWidth = 1;
  ctx.strokeStyle = ACCENT;
  ctx.strokeRect(x, y, w, h);
}
