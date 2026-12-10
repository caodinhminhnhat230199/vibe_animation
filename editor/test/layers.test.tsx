// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { TreeNode } from '../src/core/types';
import { LayersPanel } from '../src/panels/LayersPanel';

const node = (id: number, name: string, children: TreeNode[] = [], type = 'Shape'): TreeNode => ({ id, type, name, children });
const tree = node(1, 'Groups', [node(2, 'Outer', [], 'Group'), node(8, 'Layered', [node(9, 'Red'), node(13, 'Green')], 'Group')], 'Artboard');

function setup(selection: number[] = []) {
  const onSelect = vi.fn();
  render(<LayersPanel tree={tree} selection={selection} onSelect={onSelect} />);
  const row = (name: string) => screen.getByText(name).closest('[role="treeitem"]')!;
  return { onSelect, row };
}

describe('LayersPanel', () => {
  afterEach(cleanup);

  it('lists_children_top_first', () => {
    setup();
    expect(screen.getAllByRole('treeitem').map((r) => r.textContent)).toEqual(['Groups', 'Layered', 'Green', 'Red', 'Outer']);
  });

  it('click_selects_the_row', () => {
    const { onSelect, row } = setup();
    fireEvent.click(row('Layered'));
    expect(onSelect).toHaveBeenCalledWith([8]);
  });

  it('shift_and_mod_click_toggle', () => {
    const { onSelect, row } = setup([2]);
    fireEvent.click(row('Layered'), { shiftKey: true });
    expect(onSelect).toHaveBeenLastCalledWith([2, 8]);
    fireEvent.click(row('Outer'), { metaKey: true });
    expect(onSelect).toHaveBeenLastCalledWith([]);
  });

  it('marks_selected_rows', () => {
    const { row } = setup([2]);
    expect(row('Outer').getAttribute('aria-selected')).toBe('true');
    expect(row('Layered').getAttribute('aria-selected')).toBe('false');
  });
});
