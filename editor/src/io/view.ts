import type { Camera } from '../store/ui';
import { clampZoom } from '../viewport/camera';

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/**
 * The selection and camera of a saved editor block (Call 19), or null for anything but a version 1
 * block with a usable view. Selected ids the document does not have are dropped, duplicates once; the zoom is clamped.
 */
export function restoreView(block: unknown, ids: Set<number>): { selection: number[]; camera: Camera; locked: number[] } | null {
  if (typeof block !== 'object' || block === null) return null;
  const { version, selection, view, locked } = block as Record<string, unknown>;
  if (version !== 1 || typeof view !== 'object' || view === null) return null;
  const { x, y, zoom } = view as Record<string, unknown>;
  if (!finite(x) || !finite(y) || !finite(zoom) || zoom <= 0) return null;
  const kept = Array.isArray(selection) ? selection.filter((id): id is number => ids.has(id)) : [];
  const keptLocked = Array.isArray(locked) ? locked.filter((id): id is number => ids.has(id)) : [];
  return { selection: [...new Set(kept)], camera: { x, y, zoom: clampZoom(zoom) }, locked: [...new Set(keptLocked)] };
}
