/** One frame of a sprite: `cells[y * side + x]` is a palette index + 1, or 0 for transparent. */
export type Frame = Uint8Array;
export interface Sprite { side: number; palette: string[]; frames: Frame[]; fps: number }

export const SIDES = [8, 16, 24, 32, 48, 64];
export const MAX_COLORS = 32;
export const MAX_FRAMES = 16;
const KEYS = 'abcdefghijklmnopqrstuvwxyzABCDEF'; // one character per color, MAX_COLORS of them

export const blank = (side: number): Frame => new Uint8Array(side * side);
export const newSprite = (): Sprite => ({
  side: 16, frames: [blank(16)], fps: 8,
  palette: ['#1a1a1a', '#ffffff', '#e03131', '#f08c00', '#ffd43b', '#2f9e44', '#1971c2', '#9c36b5'],
});

/** The cells on the line from `a` to `b`, so a fast drag leaves no gaps. */
export function lineCells(side: number, a: number, b: number): number[] {
  const [x0, y0, x1, y1] = [a % side, Math.floor(a / side), b % side, Math.floor(b / side)];
  const steps = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0), 1);
  return Array.from({ length: steps + 1 }, (_, i) => Math.round(y0 + ((y1 - y0) * i) / steps) * side + Math.round(x0 + ((x1 - x0) * i) / steps));
}

/** `frame` with `cells` (and their mirror images) set to `value`. */
export function paint(frame: Frame, side: number, cells: number[], value: number, mirror: boolean): Frame {
  const next = frame.slice();
  for (const cell of cells) {
    next[cell] = value;
    if (mirror) next[cell - (cell % side) + side - 1 - (cell % side)] = value;
  }
  return next;
}

/** `frame` with the area of one color around `cell` set to `value`. */
export function fill(frame: Frame, side: number, cell: number, value: number): Frame {
  const from = frame[cell];
  if (from === value) return frame;
  const next = frame.slice();
  const open = [cell];
  next[cell] = value;
  while (open.length > 0) {
    const at = open.pop()!;
    const x = at % side;
    for (const [to, inside] of [[at - 1, x > 0], [at + 1, x < side - 1], [at - side, at >= side], [at + side, at < side * (side - 1)]] as const) {
      if (inside && next[to] === from) {
        next[to] = value;
        open.push(to);
      }
    }
  }
  return next;
}

/** `frame` on a grid of another size, centered; cells outside it are cut off. */
export function resize(frame: Frame, side: number, to: number): Frame {
  const next = blank(to);
  const shift = Math.floor((to - side) / 2);
  frame.forEach((value, i) => {
    const [x, y] = [(i % side) + shift, Math.floor(i / side) + shift];
    if (x >= 0 && y >= 0 && x < to && y < to) next[y * to + x] = value;
  });
  return next;
}

/** `sprite` without color `index`: its cells become transparent. */
export function removeColor(sprite: Sprite, index: number): Sprite {
  const gone = index + 1;
  return {
    ...sprite,
    palette: sprite.palette.filter((_, i) => i !== index),
    frames: sprite.frames.map((f) => f.map((v) => (v === gone ? 0 : v > gone ? v - 1 : v))),
  };
}

/** The arguments of the core's `draw_pixels` for a sprite centered at `at`. */
export function pixelArgs({ side, palette, frames, fps }: Sprite, at: [number, number], pixelSize: number, animationId?: number) {
  const rows = (frame: Frame) => Array.from({ length: side }, (_, y) =>
    Array.from(frame.subarray(y * side, (y + 1) * side), (v) => (v === 0 ? '.' : KEYS[v - 1])).join(''));
  return {
    name: 'Pixel art', at, pixelSize, palette: Object.fromEntries(palette.map((color, i) => [KEYS[i], color])),
    ...(frames.length === 1 ? { rows: rows(frames[0]) } : { frames: frames.map(rows), fps, ...(animationId !== undefined && { animationId }) }),
  };
}
