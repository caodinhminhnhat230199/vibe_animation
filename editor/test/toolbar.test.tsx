// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { Toolbar } from '../src/app/Toolbar';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

const files = { open() {}, save() {}, export() {}, importSvg() {} };

describe('Toolbar', () => {
  afterEach(cleanup);

  it('picks_shape_tools', () => {
    const ui = createStore(initialUi);
    render(<Toolbar ui={ui} files={files} />);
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
    render(<Toolbar ui={ui} files={files} />);
    const select = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Polygon or star' });
    select.focus();
    fireEvent.change(select, { target: { value: 'star' } });
    expect(document.activeElement).not.toBe(select); // shortcuts ignore a focused select
    fireEvent.click(screen.getByRole('button', { name: 'Pen (P)' }));
    expect(ui.get().tool).toBe('pen');
  });
});
