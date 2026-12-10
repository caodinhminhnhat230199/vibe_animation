import type { Bounds, Matrix } from '../core/types';
import { rotateAbout, translate } from '../tools/handles';

export interface DesignFields { x: number; y: number; w: number; h: number; rotation: number }

/** Two decimals, trailing zeros dropped; `-0` reads `0`. */
export const fmt = (v: number) => String(Number(v.toFixed(2)) || 0);

/** The selection's position (first obb corner), size and rotation in Figma's sign (Call 24), in degrees. */
export function designFields(b: Bounds | null): DesignFields | null {
  if (!b) return null;
  const { corners: [[x, y]], width, height, rotation } = b.obb;
  return { x, y, w: width, h: height, rotation: (-rotation * 180) / Math.PI || 0 }; // || 0: no -0
}

/** Moves the selection so its obb corner 0 lands on `v` along `axis`. */
export function positionMatrix(b: Bounds, axis: 'x' | 'y', v: number): Matrix {
  const [x, y] = b.obb.corners[0];
  return axis === 'x' ? translate(v - x, 0) : translate(0, v - y);
}

/** Turns the selection about its obb center so the panel reads `deg` (Figma sign, Call 24). */
export function rotationMatrix(b: Bounds, deg: number): Matrix {
  const [[x0, y0], , [x2, y2]] = b.obb.corners;
  return rotateAbout([(x0 + x2) / 2, (y0 + y2) / 2], (-deg * Math.PI) / 180 - b.obb.rotation);
}
