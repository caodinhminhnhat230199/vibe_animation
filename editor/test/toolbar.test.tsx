// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Toolbar } from '../src/app/Toolbar';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';
import { chooseMenu } from './menu';

const files = { open() {}, save() {}, export() {}, importSvg() {} };

describe('Toolbar', () => {
  afterEach(cleanup);

  it('picks_shape_tools', () => {
    const ui = createStore(initialUi);
    render(<Toolbar ui={ui} files={files} onMode={() => {}} />);
    const select = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Polygon or star' });
    expect(select.selectedOptions[0].text).toBe('⬠ Polygon');
    fireEvent.change(select, { target: { value: 'star' } });
    expect(ui.get().tool).toBe('star');
    expect(select.value).toBe('star');
    fireEvent.click(screen.getByRole('button', { name: 'Rectangle (R)' }));
    expect(ui.get().tool).toBe('rect');
    expect(select.selectedOptions[0].text).toBe('⬠ Polygon');
    fireEvent.change(select, { target: { value: 'polygon' } });
    expect(ui.get().tool).toBe('polygon');
  });

  it('blurs_the_select_after_a_pick', () => {
    const ui = createStore(initialUi);
    render(<Toolbar ui={ui} files={files} onMode={() => {}} />);
    const select = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Polygon or star' });
    select.focus();
    fireEvent.change(select, { target: { value: 'star' } });
    expect(document.activeElement).not.toBe(select); // shortcuts ignore a focused select
    fireEvent.click(screen.getByRole('button', { name: 'Pen (P)' }));
    expect(ui.get().tool).toBe('pen');
    fireEvent.click(screen.getByRole('button', { name: 'Text (T)' }));
    expect(ui.get().tool).toBe('text');
    fireEvent.click(screen.getByRole('button', { name: 'Bone (B)' }));
    expect(ui.get().tool).toBe('bone');
  });

  it('mode_buttons', () => {
    const ui = createStore(initialUi);
    const onMode = vi.fn();
    render(<Toolbar ui={ui} files={files} onMode={onMode} />);
    const group = screen.getByRole('group', { name: 'Mode' });
    const design = screen.getByRole('button', { name: 'Design' });
    const animate = screen.getByRole('button', { name: 'Animate' });
    expect(group.contains(design) && group.contains(animate)).toBe(true);
    expect([design.getAttribute('aria-pressed'), animate.getAttribute('aria-pressed')]).toEqual(['true', 'false']);
    animate.focus();
    fireEvent.click(animate);
    expect(onMode).toHaveBeenCalledWith('animate');
    expect(document.activeElement).not.toBe(animate); // Enter goes back to play
    expect(animate.getAttribute('aria-pressed')).toBe('false'); // App decides
    act(() => ui.set({ mode: 'animate' }));
    expect([design.getAttribute('aria-pressed'), animate.getAttribute('aria-pressed')]).toEqual(['false', 'true']);
  });

  it('preview_button', () => {
    const ui = createStore(initialUi);
    const onPreview = vi.fn();
    const view = render(<Toolbar ui={ui} files={files} onMode={() => {}} hasMachines={false} onPreview={onPreview} />);
    const btn = screen.getByRole('button', { name: 'Preview' }) as HTMLButtonElement;
    expect(btn.disabled).toBe(true);
    expect(btn.title).toBe('Preview (⇧Space)');
    expect(btn.getAttribute('aria-pressed')).toBe('false');

    view.rerender(<Toolbar ui={ui} files={files} onMode={() => {}} hasMachines onPreview={onPreview} />);
    expect(btn.disabled).toBe(false);
    btn.focus();
    fireEvent.click(btn);
    expect(onPreview).toHaveBeenCalledOnce();
    expect(document.activeElement).not.toBe(btn);

    act(() => ui.set({ preview: true }));
    expect(btn.getAttribute('aria-pressed')).toBe('true');
  });

  it('undo_redo_zoom_menu_view_toggles_and_dirty_indicator', () => {
    const ui = createStore(initialUi);
    const onUndo = vi.fn();
    const onRedo = vi.fn();
    const onZoomPreset = vi.fn();
    const view = render(
      <Toolbar
        ui={ui}
        files={files}
        onMode={() => {}}
        canUndo={false}
        canRedo
        onUndo={onUndo}
        onRedo={onRedo}
        onZoomPreset={onZoomPreset}
        dirty
      />,
    );
    expect((screen.getByRole('button', { name: 'Undo' }) as HTMLButtonElement).disabled).toBe(true);
    const redo = screen.getByRole('button', { name: 'Redo' }) as HTMLButtonElement;
    expect(redo.disabled).toBe(false);
    fireEvent.click(redo);
    expect(onRedo).toHaveBeenCalledOnce();

    // Dirty dot appears next to file name.
    expect(screen.getByText('Untitled •')).toBeTruthy();

    // Zoom preset dropdown dispatches exact scale and fit.
    const zoom = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Zoom level' });
    expect(zoom.selectedOptions[0].text).toBe('100%');
    fireEvent.change(zoom, { target: { value: '2' } });
    expect(onZoomPreset).toHaveBeenCalledWith(2);
    fireEvent.change(zoom, { target: { value: 'fit' } });
    expect(onZoomPreset).toHaveBeenCalledWith('fit');

    // View options popover toggles Show Bones and Rulers.
    fireEvent.click(screen.getByRole('button', { name: 'View options' }));
    const bones = screen.getByRole<HTMLInputElement>('checkbox', { name: 'Show Bones' });
    const rulers = screen.getByRole<HTMLInputElement>('checkbox', { name: 'Rulers' });
    expect(bones.checked).toBe(true);
    expect(rulers.checked).toBe(false);
    fireEvent.click(bones);
    fireEvent.click(rulers);
    expect(ui.get().viewOptions?.showBones).toBe(false);
    expect(ui.get().viewOptions?.rulers).toBe(true);

    // Rerender clean clears dirty dot.
    view.rerender(<Toolbar ui={ui} files={files} onMode={() => {}} dirty={false} />);
    expect(screen.getByText('Untitled')).toBeTruthy();
  });

  it('arrange_menu_runs_the_shortcut_actions_on_a_selection', () => {
    const ui = createStore(initialUi);
    const actions = { selectAll: vi.fn(), bringToFront: vi.fn(), flipHorizontal: vi.fn() };
    const view = render(<Toolbar ui={ui} files={files} onMode={() => {}} actions={actions} />);
    chooseMenu('Edit', 'Select all');
    expect(actions.selectAll).toHaveBeenCalledTimes(1);
    chooseMenu('Arrange', 'Bring to front'); // disabled without a selection
    expect(actions.bringToFront).not.toHaveBeenCalled();
    fireEvent.keyDown(screen.getByRole('menu', { name: 'Arrange' }), { key: 'Escape' });
    view.rerender(<Toolbar ui={ui} files={files} onMode={() => {}} actions={actions} hasSelection />);
    chooseMenu('Arrange', 'Bring to front');
    chooseMenu('Arrange', 'Flip horizontal');
    expect(actions.bringToFront).toHaveBeenCalledTimes(1);
    expect(actions.flipHorizontal).toHaveBeenCalledTimes(1);
  });

  it('groups_file_edit_view_and_insert_commands_into_application_menus', () => {
    const ui = createStore(initialUi);
    const open = vi.fn();
    const saveAs = vi.fn();
    const importSvg = vi.fn();
    const onNewProject = vi.fn();
    render(<Toolbar ui={ui} files={{ ...files, open, saveAs, importSvg }} onMode={() => {}} onNewProject={onNewProject}
      canUndo={false} onUndo={() => {}} onRedo={() => {}} />);
    expect(screen.getByRole('menubar', { name: 'Application menu' })).toBeDefined();
    expect(screen.queryByRole('menu')).toBeNull();

    fireEvent.click(screen.getByRole('menuitem', { name: 'File' }));
    expect(screen.getByRole('menu', { name: 'File' }).textContent).toBe('New projectOpen…⌘OSave⌘SSave as…Export .vbie…⇧⌘E');
    fireEvent.click(screen.getByRole('menuitem', { name: /^Save as/ }));
    expect(saveAs).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('menu')).toBeNull();

    // Hovering another menu while one is open switches to it; Escape closes and returns focus.
    fireEvent.click(screen.getByRole('menuitem', { name: 'File' }));
    fireEvent.pointerEnter(screen.getByRole('menuitem', { name: 'Edit' }));
    expect(screen.getByRole('menuitem', { name: /^Undo/ }).hasAttribute('disabled')).toBe(true);
    fireEvent.keyDown(screen.getByRole('menu', { name: 'Edit' }), { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('menuitem', { name: 'Edit' }));

    fireEvent.click(screen.getByRole('menuitem', { name: 'View' }));
    const rulers = screen.getByRole('menuitemcheckbox', { name: 'Rulers' });
    expect(rulers.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(rulers);
    expect(ui.get().viewOptions?.rulers).toBe(true);

    fireEvent.click(screen.getByRole('menuitem', { name: 'Insert' }));
    fireEvent.click(screen.getByRole('menuitem', { name: /^Import SVG/ }));
    expect(importSvg).toHaveBeenCalledTimes(1);

    act(() => ui.set({ preview: true }));
    fireEvent.click(screen.getByRole('menuitem', { name: 'File' }));
    expect(screen.getByRole('menuitem', { name: /^Open/ }).hasAttribute('disabled')).toBe(true);
    expect(open).not.toHaveBeenCalled();
    expect(onNewProject).not.toHaveBeenCalled();
  });
});

