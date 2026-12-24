import { describe, expect, it } from 'vitest';
import { restoreView } from '../src/io/view';
import { MAX_ZOOM, MIN_ZOOM } from '../src/viewport/camera';

describe('restoreView', () => {
  it('restore_ignores_unknown_editor_block', () => {
    const ids = new Set([1, 2]);
    expect(restoreView(null, ids)).toBeNull();
    expect(restoreView(5, ids)).toBeNull();
    expect(restoreView({ version: 2, selection: [2], view: { x: 0, y: 0, zoom: 1 } }, ids)).toBeNull();
    expect(restoreView({ version: 1, view: { x: 0, y: 0, zoom: 0 } }, ids)).toBeNull();
    expect(restoreView({ version: 1, view: { x: Infinity, y: 0, zoom: 1 } }, ids)).toBeNull();
    expect(restoreView({ version: 1, selection: [2] }, ids)).toBeNull();
  });

  it('open_restores_or_clears_selection', () => {
    const block = { version: 1, selection: [2, 99], view: { x: 1, y: 2, zoom: 3 } };
    expect(restoreView(block, new Set([1, 2]))).toEqual({ selection: [2], camera: { x: 1, y: 2, zoom: 3 }, locked: [] });
    expect(restoreView({ ...block, selection: [2, 2, 1, 2], locked: [1, 99, 1] }, new Set([1, 2]))).toEqual({
      selection: [2, 1], camera: { x: 1, y: 2, zoom: 3 }, locked: [1],
    });
    expect(restoreView({ version: 1, selection: 'x', view: { x: 1, y: 2, zoom: 3 } }, new Set([1]))).toEqual({ selection: [], camera: { x: 1, y: 2, zoom: 3 }, locked: [] });
  });

  it('restore_keeps_only_usable_hidden_opacities', () => {
    const block = { version: 1, selection: [], view: { x: 0, y: 0, zoom: 1 }, hiddenOpacity: { 1: 0.4, 2: 0, 3: 'x', 4: 7, 99: 0.5, y: 0.5 } };
    expect(restoreView(block, new Set([1, 2, 3, 4]))!.hiddenOpacity).toEqual({ 1: 0.4 });
    expect(restoreView(block, new Set([1]), (id) => id === 99)!.hiddenOpacity).toEqual({ 99: 0.5 }); // on another artboard
    expect(restoreView({ ...block, hiddenOpacity: null }, new Set([1]))).not.toHaveProperty('hiddenOpacity');
  });

  it('restore_clamps_the_zoom', () => {
    const at = (zoom: number) => restoreView({ version: 1, selection: [], view: { x: 0, y: 0, zoom } }, new Set())!.camera.zoom;
    expect(at(1e-9)).toBe(MIN_ZOOM);
    expect(at(1e9)).toBe(MAX_ZOOM);
    expect(at(3)).toBe(3);
  });
});
