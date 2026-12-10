import { describe, expect, it } from 'vitest';
import { restoreView } from '../src/io/view';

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
    expect(restoreView(block, new Set([1, 2]))).toEqual({ selection: [2], camera: { x: 1, y: 2, zoom: 3 } });
    expect(restoreView({ version: 1, selection: 'x', view: { x: 1, y: 2, zoom: 3 } }, new Set([1]))).toEqual({ selection: [], camera: { x: 1, y: 2, zoom: 3 } });
  });
});
