// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Toolbar } from '../src/app/Toolbar';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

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
});
