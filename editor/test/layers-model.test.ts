import { describe, expect, it } from 'vitest';
import { topmost } from '../src/app/selection';
import type { TreeNode } from '../src/core/types';
import { dropTarget, lastRow, rows, zoneAt } from '../src/panels/layers';

const node = (id: number, name: string, children: TreeNode[] = [], type = 'Shape'): TreeNode => ({ id, type, name, children });
const tree = node(1, 'Groups', [node(2, 'Outer', [], 'Group'), node(8, 'Layered', [node(9, 'Red'), node(13, 'Green')], 'Group')], 'Artboard');

describe('layers model', () => {
  it('drop_targets', () => {
    expect(dropTarget(tree, [2], 13, 'above')).toEqual({ parentId: 8, index: 2 });
    expect(dropTarget(tree, [2], 13, 'below')).toEqual({ parentId: 8, index: 1 });
    expect(dropTarget(tree, [2], 9, 'below')).toEqual({ parentId: 8, index: 0 });
    expect(dropTarget(tree, [13], 9, 'above')).toEqual({ parentId: 8, index: 1 });
    expect(dropTarget(tree, [8], 9, 'above')).toBeNull();
    expect(dropTarget(tree, [8], 8, 'into')).toBeNull();
    expect(dropTarget(tree, [13], 1, 'into')).toEqual({ parentId: 1 });
    expect(dropTarget(tree, [13], 2, 'into')).toEqual({ parentId: 2 });
    expect(dropTarget(tree, [13], 1, 'above')).toBeNull();
  });

  it('zones', () => {
    expect(zoneAt(4, 20, true)).toBe('above');
    expect(zoneAt(10, 20, true)).toBe('into');
    expect(zoneAt(16, 20, true)).toBe('below');
    expect(zoneAt(9, 20, false)).toBe('above');
    expect(zoneAt(11, 20, false)).toBe('below');
  });

  it('rows_hide_collapsed_children', () => {
    expect(rows(tree, new Set([8])).map((r) => r.node.name)).toEqual(['Groups', 'Layered', 'Outer']);
  });

  it('last_row_of_a_subtree', () => {
    const layered = tree.children[1];
    expect(lastRow(layered, new Set())).toBe(9);
    expect(lastRow(layered, new Set([8]))).toBe(8);
    expect(lastRow(tree.children[0], new Set())).toBe(2);
  });

  it('topmost_drops_nested_ids', () => {
    expect(topmost(tree, [9, 8, 2])).toEqual([8, 2]);
  });
});
