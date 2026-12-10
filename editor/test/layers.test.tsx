// @vitest-environment jsdom
import { cleanup, createEvent, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { TreeNode } from '../src/core/types';
import { LayersPanel } from '../src/panels/LayersPanel';

const node = (id: number, name: string, children: TreeNode[] = [], type = 'Shape'): TreeNode => ({ id, type, name, children });
const tree = node(1, 'Groups', [node(2, 'Outer', [], 'Group'), node(8, 'Layered', [node(9, 'Red'), node(13, 'Green')], 'Group')], 'Artboard');

function setup(selection: number[] = []) {
  const onSelect = vi.fn();
  const onRename = vi.fn();
  const onPlace = vi.fn();
  render(<LayersPanel tree={tree} selection={selection} onSelect={onSelect} onRename={onRename} onPlace={onPlace} />);
  const row = (name: string) => screen.getByText(name).closest('[role="treeitem"]')!;
  return { onSelect, onRename, onPlace, row };
}

const names = () => screen.getAllByRole('treeitem').map((r) => r.textContent);
const dataTransfer = { setData: vi.fn(), effectAllowed: '', dropEffect: '' };

/** Drags the row named `from` onto the row named `to` at `clientY` (rows are 20 px tall at top 0). */
function drag(row: (name: string) => Element, from: string, to: string, clientY: number) {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue({ top: 0, height: 20 } as DOMRect);
  // jsdom has no DragEvent: the generic Event it falls back to drops `clientY`, so set it by hand.
  const at = (e: Event) => Object.defineProperty(e, 'clientY', { value: clientY });
  fireEvent.dragStart(row(from), { dataTransfer });
  fireEvent(row(to), at(createEvent.dragOver(row(to), { dataTransfer })));
  fireEvent(row(to), at(createEvent.drop(row(to), { dataTransfer })));
}

describe('LayersPanel', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('lists_children_top_first', () => {
    setup();
    expect(names()).toEqual(['Groups', 'Layered', 'Green', 'Red', 'Outer']);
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

  it('double_click_renames', () => {
    const { onRename, row } = setup();
    const rename = (key: string, value: string) => {
      fireEvent.doubleClick(row('Outer'));
      const input = screen.getByRole('textbox') as HTMLInputElement;
      expect(input.value).toBe('Outer');
      fireEvent.change(input, { target: { value } });
      fireEvent.keyDown(input, { key });
      expect(screen.queryByRole('textbox')).toBeNull();
    };
    rename('Enter', 'Box');
    expect(onRename).toHaveBeenCalledWith(2, 'Box');
    onRename.mockClear();
    rename('Escape', 'Box');
    rename('Enter', '');
    expect(onRename).not.toHaveBeenCalled();
  });

  it('drop_places_the_dragged_row', () => {
    const { onPlace, row } = setup();
    drag(row, 'Red', 'Green', 4);
    expect(onPlace).toHaveBeenCalledWith([9], { parentId: 8, index: 1 });
  });

  it('dragging_a_selected_row_moves_the_selection', () => {
    const { onPlace, row } = setup([9, 13]);
    drag(row, 'Red', 'Outer', 10);
    expect(onPlace).toHaveBeenCalledWith([9, 13], { parentId: 2 });
  });

  it('chevron_collapses', () => {
    const { row } = setup();
    fireEvent.click(within(row('Layered') as HTMLElement).getByRole('button'));
    expect(names()).toEqual(['Groups', 'Layered', 'Outer']);
  });
});
