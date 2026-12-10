import type { Pt2, Rect } from '../core/types';
import type { Camera } from '../store/ui';

// Call 23: screen = artboard · zoom + (x, y), in CSS px.
export const MIN_ZOOM = 0.02;
export const MAX_ZOOM = 256;

export const clampZoom = (z: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, z));

export const toScreen = (c: Camera, [x, y]: Pt2): Pt2 => [x * c.zoom + c.x, y * c.zoom + c.y];
export const toArtboard = (c: Camera, [x, y]: Pt2): Pt2 => [(x - c.x) / c.zoom, (y - c.y) / c.zoom];
export const panBy = (c: Camera, dx: number, dy: number): Camera => ({ x: c.x + dx, y: c.y + dy, zoom: c.zoom });

/** Sets the zoom (clamped) so the artboard point under (sx, sy) stays there. */
function zoomTo(c: Camera, sx: number, sy: number, zoom: number): Camera {
  const [ax, ay] = toArtboard(c, [sx, sy]);
  const z = clampZoom(zoom);
  return { x: sx - ax * z, y: sy - ay * z, zoom: z };
}

export const zoomAt = (c: Camera, sx: number, sy: number, factor: number): Camera => zoomTo(c, sx, sy, c.zoom * factor);

export const wheelZoomFactor = (deltaY: number): number => 2 ** (-Math.min(50, Math.max(-50, deltaY)) / 50);

/** Wheel pans; ⌘/Ctrl+wheel and pinch (ctrlKey wheel) zoom about the cursor. `deltaMode` 1 (lines) is ×16. */
export function wheel(c: Camera, e: { deltaX: number; deltaY: number; deltaMode: number; mod: boolean; x: number; y: number }): Camera {
  const k = e.deltaMode === 1 ? 16 : 1;
  return e.mod ? zoomAt(c, e.x, e.y, wheelZoomFactor(e.deltaY * k)) : panBy(c, -e.deltaX * k, -e.deltaY * k);
}

/** Fits `rect` (artboard units) in the view, centered, with `padding` CSS px on each side. */
export function zoomToRect([x, y, w, h]: Rect, viewW: number, viewH: number, padding = 48): Camera {
  let zoom = Math.min((viewW - 2 * padding) / w, (viewH - 2 * padding) / h);
  if (!(zoom > 0)) zoom = 1; // NaN (empty rect in an empty view) or a view smaller than the padding
  zoom = clampZoom(zoom);
  return { x: viewW / 2 - (x + w / 2) * zoom, y: viewH / 2 - (y + h / 2) * zoom, zoom };
}

export const zoom100 = (c: Camera, viewW: number, viewH: number): Camera => zoomTo(c, viewW / 2, viewH / 2, 1);
