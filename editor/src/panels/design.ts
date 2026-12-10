import type { Bounds } from '../core/types';

export interface DesignFields { x: string; y: string; w: string; h: string; rotation: string }

/** Two decimals, trailing zeros dropped; `-0` reads `0`. */
const fmt = (v: number) => String(Number(v.toFixed(2)) || 0);

/** The selection's position (first obb corner), size and rotation in Figma's sign (Call 24). */
export function designFields(b: Bounds | null): DesignFields {
  if (!b) return { x: '', y: '', w: '', h: '', rotation: '' };
  const { corners: [[x, y]], width, height, rotation } = b.obb;
  return { x: fmt(x), y: fmt(y), w: fmt(width), h: fmt(height), rotation: fmt((-rotation * 180) / Math.PI) };
}
