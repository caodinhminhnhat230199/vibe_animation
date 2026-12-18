// @vitest-environment jsdom
import { cleanup, createEvent, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { TreeNode } from '../src/core/types';
import { LayersPanel } from '../src/panels/LayersPanel';

const node = (id: number, name: string, children: TreeNode[] = [], type = 'Shape', mask?: TreeNode['mask'], hidden?: boolean): TreeNode =>
  ({ id, type, name, ...(mask ? { mask } : {}), ...(hidden ? { hidden } : {}), children });
const tree = node(1, 'Groups', [node(2, 'Outer', [], 'Group'), node(8, 'Layered', [node(9, 'Red'), node(13, 'Green')], 'Group')], 'Artboard');

function setup(
  selection: number[] = [],
  customTree: TreeNode = tree,
  opts: { locked?: number[] } = {},
) {
  const onSelect = vi.fn();
  const onRename = vi.fn();
  const onPlace = vi.fn();
  const onMask = vi.fn();
  const onToggleHidden = vi.fn();
  const onToggleLock = vi.fn();
  const onDuplicate = vi.fn();
  const onDelete = vi.fn();
  const onGroup = vi.fn();
  const onUngroup = vi.fn();
  render(
    <LayersPanel
      tree={customTree}
      selection={selection}
      locked={opts.locked}
      onSelect={onSelect}
      onRename={onRename}
      onPlace={onPlace}
      onMask={onMask}
      onToggleHidden={onToggleHidden}
      onToggleLock={onToggleLock}
      onDuplicate={onDuplicate}
      onDelete={onDelete}
      onGroup={onGroup}
      onUngroup={onUngroup}
    />,
  );
  const row = (name: string) => screen.getByText(name).closest('[role="treeitem"]')!;
  return { onSelect, onRename, onPlace, onMask, onToggleHidden, onToggleLock, onDuplicate, onDelete, onGroup, onUngroup, row };
}

const names = () => screen.getAllByRole('treeitem').map((r) => r.textContent);
const dataTransfer = { setData: vi.fn(), effectAllowed: '', dropEffect: '' };

/** Drags the row named `from` onto the row named `to` at `clientY` (rows are 20 px tall at top 0). */
function drag(row: (name: string) => Element, from: string, to: string, clientY: number) {
  hover(row, from, to, clientY);
  fireEvent(row(to), at(createEvent.drop(row(to), { dataTransfer }), clientY));
}

// jsdom has no DragEvent: the generic Event it falls back to drops `clientY`, so set it by hand.
const at = (e: Event, clientY: number) => Object.defineProperty(e, 'clientY', { value: clientY });

/** Starts dragging `from` and holds it over `to` at `clientY`. */
function hover(row: (name: string) => Element, from: string, to: string, clientY: number) {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue({ top: 0, height: 20 } as DOMRect);
  fireEvent.dragStart(row(from), { dataTransfer });
  fireEvent(row(to), at(createEvent.dragOver(row(to), { dataTransfer }), clientY));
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

  it('shift_click_selects_contiguous_range_and_mod_click_toggles', () => {
    const { onSelect, row } = setup([2]);
    // Visible order: Groups(1), Layered(8), Green(13), Red(9), Outer(2). Range from 2 to 8 = [8, 13, 9, 2].
    fireEvent.click(row('Layered'), { shiftKey: true });
    expect(onSelect).toHaveBeenLastCalledWith([8, 13, 9, 2]);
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
    rename('Enter', ' Box ');
    expect(onRename).toHaveBeenCalledWith(2, 'Box');
    onRename.mockClear();
    rename('Escape', 'Box');
    rename('Enter', '');
    rename('Enter', '   ');
    expect(onRename).not.toHaveBeenCalled();
  });

  it('a_click_in_the_rename_input_does_not_select', () => {
    const { onSelect, row } = setup();
    fireEvent.doubleClick(row('Outer'));
    onSelect.mockClear();
    fireEvent.click(screen.getByRole('textbox'));
    expect(onSelect).not.toHaveBeenCalled();
  });

  it('leaving_the_tree_clears_the_indicator', () => {
    const { row } = setup();
    hover(row, 'Red', 'Green', 4);
    expect(row('Green').className).toContain('drop-above');
    fireEvent.dragLeave(screen.getByRole('tree'), { relatedTarget: null });
    expect(document.querySelector('[class*="drop-"]')).toBeNull();
  });

  it('below_an_expanded_group_marks_its_last_visible_row', () => {
    const { onPlace, row } = setup();
    hover(row, 'Outer', 'Layered', 18);
    expect(row('Red').className).toContain('drop-below');
    expect(row('Layered').className).not.toContain('drop-');
    fireEvent(row('Layered'), at(createEvent.drop(row('Layered'), { dataTransfer }), 18));
    expect(onPlace).toHaveBeenCalledWith([2], { parentId: 1, index: 0 });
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
    fireEvent.click(within(row('Layered') as HTMLElement).getByRole('button', { name: 'Collapse' }));
    expect(names()).toEqual(['Groups', 'Layered', 'Outer']);
  });

  it('layers_search_filters_preserving_ancestors', () => {
    setup();
    const search = screen.getByRole('searchbox', { name: 'Filter layers' });
    fireEvent.change(search, { target: { value: 'red' } });
    // Red is nested under Layered -> Groups; Outer & Green are filtered out.
    expect(names()).toEqual(['Groups', 'Layered', 'Red']);
    fireEvent.click(screen.getByRole('button', { name: 'Clear filter' }));
    expect(names()).toEqual(['Groups', 'Layered', 'Green', 'Red', 'Outer']);
  });

  it('eye_and_lock_buttons_toggle_layer_state_without_selecting', () => {
    const hiddenTree = node(1, 'Board', [
      node(2, 'VisibleShape', [], 'Shape'),
      node(3, 'HiddenShape', [], 'Shape', undefined, true),
    ], 'Artboard');
    const { onSelect, onToggleHidden, onToggleLock, row } = setup([], hiddenTree, { locked: [3] });
    fireEvent.click(within(row('VisibleShape') as HTMLElement).getByRole('button', { name: 'Hide layer' }));
    expect(onToggleHidden).toHaveBeenCalledWith(2, true);
    expect(onSelect).not.toHaveBeenCalled();

    fireEvent.click(within(row('HiddenShape') as HTMLElement).getByRole('button', { name: 'Show layer' }));
    expect(onToggleHidden).toHaveBeenCalledWith(3, false);

    fireEvent.click(within(row('VisibleShape') as HTMLElement).getByRole('button', { name: 'Lock layer' }));
    expect(onToggleLock).toHaveBeenCalledWith(2, true);

    fireEvent.click(within(row('HiddenShape') as HTMLElement).getByRole('button', { name: 'Unlock layer' }));
    expect(onToggleLock).toHaveBeenCalledWith(3, false);
  });

  it('context_menu_supports_duplicate_group_ungroup_delete_and_collapse_all', () => {
    const { onDuplicate, onGroup, onUngroup, onDelete, row } = setup([9, 13]);
    fireEvent.contextMenu(row('Red'), { clientX: 40, clientY: 50 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Duplicate' }));
    expect(onDuplicate).toHaveBeenCalledWith([9, 13]);

    fireEvent.contextMenu(row('Red'), { clientX: 40, clientY: 50 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Group' }));
    expect(onGroup).toHaveBeenCalledWith([9, 13]);

    fireEvent.contextMenu(row('Layered'), { clientX: 40, clientY: 50 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Ungroup' }));
    expect(onUngroup).toHaveBeenCalledWith([8]);

    fireEvent.contextMenu(row('Outer'), { clientX: 40, clientY: 50 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Delete' }));
    expect(onDelete).toHaveBeenCalledWith([2]);

    fireEvent.contextMenu(row('Groups'), { clientX: 40, clientY: 50 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Collapse all' }));
    expect(names()).toEqual(['Groups', 'Layered', 'Outer']);
  });

  it('context_menu_toggles_shape_mask_and_renders_badges', () => {
    const maskedTree = node(1, 'Board', [
      node(2, 'Grp', [], 'Group'),
      node(3, 'Plain'),
      node(4, 'Alpha', [], 'Shape', 'alpha'),
      node(5, 'Lum', [], 'Shape', 'luminance'),
      node(6, 'Pic', [], 'Image'),
    ], 'Artboard');
    const { onMask, row } = setup([], maskedTree);

    // Mask badges show on alpha & luminance Shapes only.
    expect(within(row('Alpha') as HTMLElement).getByLabelText('Alpha mask')).toBeTruthy();
    expect(within(row('Lum') as HTMLElement).getByLabelText('Luminance mask')).toBeTruthy();
    expect(within(row('Plain') as HTMLElement).queryByLabelText(/mask/i)).toBeNull();

    // Non-Shapes (Artboard, Group, Image) never show "Use as mask".
    for (const label of ['Board', 'Grp', 'Pic']) {
      fireEvent.contextMenu(row(label));
      const m = screen.getByRole('menu', { name: 'Layer menu' });
      expect(within(m).queryByRole('menuitem', { name: /mask/i }), label).toBeNull();
    }

    // Shape without mask -> "Use as mask" -> onMask(3, true), menu closes.
    fireEvent.contextMenu(row('Plain'), { clientX: 40, clientY: 50 });
    const menu = screen.getByRole('menu', { name: 'Layer menu' });
    fireEvent.click(within(menu).getByRole('menuitem', { name: 'Use as mask' }));
    expect(onMask).toHaveBeenCalledWith(3, true);
    expect(screen.queryByRole('menu', { name: 'Layer menu' })).toBeNull();

    // Masked Shape -> "Stop using as mask" -> onMask(4, false).
    fireEvent.contextMenu(row('Alpha'), { clientX: 40, clientY: 70 });
    fireEvent.click(within(screen.getByRole('menu', { name: 'Layer menu' })).getByRole('menuitem', { name: 'Stop using as mask' }));
    expect(onMask).toHaveBeenCalledWith(4, false);

    // Escape, outside pointerdown, window blur, and scroll all close the menu cleanly.
    for (const dismiss of [
      () => fireEvent.keyDown(window, { key: 'Escape' }),
      () => fireEvent.pointerDown(document.body),
      () => fireEvent(window, new Event('blur')),
      () => fireEvent.scroll(window),
    ]) {
      fireEvent.contextMenu(row('Plain'), { clientX: 20, clientY: 30 });
      expect(screen.getByRole('menu', { name: 'Layer menu' })).toBeTruthy();
      dismiss();
      expect(screen.queryByRole('menu', { name: 'Layer menu' })).toBeNull();
    }
  });
});
