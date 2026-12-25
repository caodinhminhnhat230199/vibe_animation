// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ArtboardBar, AssetsPanel } from '../src/panels/AssetsPanel';

describe('ArtboardBar and AssetsPanel', () => {
  afterEach(cleanup);

  it('switches_and_creates_artboards_with_presets', () => {
    const onSelect = vi.fn();
    const onAdd = vi.fn();
    render(
      <ArtboardBar
        artboards={[
          { id: 1, name: 'Main', width: 400, height: 400, active: true },
          { id: 20, name: 'Mobile', width: 390, height: 844, active: false },
        ]}
        onSelectArtboard={onSelect}
        onAddArtboard={onAdd}
        onDeleteArtboard={vi.fn()}
      />,
    );
    const switcher = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Active artboard' });
    expect(switcher.value).toBe('1');
    fireEvent.change(switcher, { target: { value: '20' } });
    expect(onSelect).toHaveBeenCalledWith(20);

    const add = screen.getByRole<HTMLSelectElement>('combobox', { name: 'Add artboard' });
    fireEvent.change(add, { target: { value: '1' } }); // Card 800x600
    expect(onAdd).toHaveBeenCalledWith(800, 600);
  });

  it('deletes_the_active_artboard_but_never_the_last_one', () => {
    const onDelete = vi.fn();
    const boards = [
      { id: 1, name: 'Main', width: 400, height: 400, active: false },
      { id: 20, name: 'Mobile', width: 390, height: 844, active: true },
    ];
    const bar = (artboards: typeof boards) => (
      <ArtboardBar artboards={artboards} onSelectArtboard={vi.fn()} onAddArtboard={vi.fn()} onDeleteArtboard={onDelete} />
    );
    const view = render(bar(boards));
    fireEvent.click(screen.getByRole('button', { name: 'Delete artboard' }));
    expect(onDelete).toHaveBeenCalledWith(20);
    view.rerender(bar(boards.slice(0, 1)));
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Delete artboard' }).disabled).toBe(true);
  });

  it('updates_swatches_applies_color_and_deletes_unused_assets', () => {
    const onUpdateSwatch = vi.fn();
    const onApplySwatch = vi.fn();
    const onDeleteAsset = vi.fn();
    render(
      <AssetsPanel
        assets={{
          swatches: [{ color: '#80112233', count: 3, objectIds: [5, 8, 11] }],
          fonts: [
            { id: 30, name: 'Inter', byteLength: 4096, usageCount: 2 },
            { id: 31, name: 'UnusedFont', byteLength: 2048, usageCount: 0 },
          ],
          images: [{ id: 40, name: 'Bg', mime: 'image/png', byteLength: 8192, usageCount: 0 }],
        }}
        hasSelection
        onUpdateSwatch={onUpdateSwatch}
        onApplySwatch={onApplySwatch}
        onDeleteAsset={onDeleteAsset}
      />,
    );

    const picker = screen.getByLabelText('Edit swatch #80112233') as HTMLInputElement;
    fireEvent.change(picker, { target: { value: '#ff00aa' } });
    // Preserves alpha channel 80!
    expect(onUpdateSwatch).toHaveBeenCalledWith([5, 8, 11], '#80FF00AA');

    fireEvent.click(screen.getByRole('button', { name: 'Apply' }));
    expect(onApplySwatch).toHaveBeenCalledWith('#80112233');

    // Used font has no delete button; unused font and image do.
    expect(screen.queryByRole('button', { name: 'Delete font Inter' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Delete font UnusedFont' }));
    expect(onDeleteAsset).toHaveBeenCalledWith(31);
    fireEvent.click(screen.getByRole('button', { name: 'Delete image Bg' }));
    expect(onDeleteAsset).toHaveBeenCalledWith(40);
  });
});
