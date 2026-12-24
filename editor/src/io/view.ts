import type { EditorBlock } from '../core/types';
import type { Camera, UiState } from '../store/ui';
import { clampZoom } from '../viewport/camera';

const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

export interface RestoredView { selection: number[]; camera: Camera; locked: number[]; hiddenOpacity?: Record<number, number> }

/** The editor block a file or a session snapshot stores; `restoreView` reads it back. */
export function viewBlock(s: UiState): EditorBlock {
  const locked = s.locked ?? [];
  const hiddenOpacity = s.hiddenOpacity ?? {};
  return {
    version: 1,
    selection: s.selection,
    view: s.camera,
    ...(locked.length > 0 ? { locked } : {}),
    ...(Object.keys(hiddenOpacity).length > 0 ? { hiddenOpacity } : {}),
  };
}

/**
 * The selection and camera of a saved editor block (Call 19), or null for anything but a version 1
 * block with a usable view. `ids`: the open artboard's; a hidden layer's opacity is kept for the other artboards too.
 * Selected ids the document does not have are dropped, duplicates once; the zoom is clamped.
 */
export function restoreView(block: unknown, ids: Set<number>): RestoredView | null {
  if (typeof block !== 'object' || block === null) return null;
  const { version, selection, view, locked, hiddenOpacity } = block as Record<string, unknown>;
  if (version !== 1 || typeof view !== 'object' || view === null) return null;
  const { x, y, zoom } = view as Record<string, unknown>;
  if (!finite(x) || !finite(y) || !finite(zoom) || zoom <= 0) return null;
  const kept = Array.isArray(selection) ? selection.filter((id): id is number => ids.has(id)) : [];
  const keptLocked = Array.isArray(locked) ? locked.filter((id): id is number => ids.has(id)) : [];
  const opacities = typeof hiddenOpacity === 'object' && hiddenOpacity !== null
    ? Object.entries(hiddenOpacity).filter(([id, v]) => /^\d+$/.test(id) && finite(v) && v > 0 && v <= 1)
    : [];
  return {
    selection: [...new Set(kept)], camera: { x, y, zoom: clampZoom(zoom) }, locked: [...new Set(keptLocked)],
    ...(opacities.length > 0 && { hiddenOpacity: Object.fromEntries(opacities) }),
  };
}
