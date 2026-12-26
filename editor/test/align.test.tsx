// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { alignCommands, computeAlignDeltas } from '../src/panels/align';
import { AlignBar } from '../src/panels/AlignBar';

describe('align and distribute', () => {
  afterEach(cleanup);

  it('aligns_single_node_to_artboard', () => {
    const deltas = computeAlignDeltas([{ id: 2, aabb: [10, 20, 40, 30] }], [0, 0, 200, 100], 'centerH');
    expect(deltas).toEqual([{ id: 2, dx: 70, dy: 0 }]); // center 30 -> 100
    const bottom = computeAlignDeltas([{ id: 2, aabb: [10, 20, 40, 30] }], [0, 0, 200, 100], 'bottom');
    expect(bottom).toEqual([{ id: 2, dx: 0, dy: 50 }]); // y2 50 -> 100
  });

  it('aligns_multiple_nodes_to_selection_bounds_in_one_batch', () => {
    const boxes = [
      { id: 2, aabb: [10, 20, 40, 20] as [number, number, number, number] },
      { id: 3, aabb: [80, 50, 20, 30] as [number, number, number, number] },
    ];
    const cmds = alignCommands(boxes, [0, 0, 400, 400], 'left');
    expect(cmds).toEqual([{ op: 'transform', ids: [3], matrix: [1, 0, 0, 1, -70, 0] }]);
    const right = alignCommands(boxes, [0, 0, 400, 400], 'right');
    expect(right).toEqual([{ op: 'transform', ids: [2], matrix: [1, 0, 0, 1, 50, 0] }]);
  });

  it('flip_buttons_report_their_axis', () => {
    const onFlip = vi.fn();
    render(<AlignBar count={1} onAlign={() => {}} onFlip={onFlip} />);
    fireEvent.click(screen.getByRole('button', { name: 'Flip horizontal' }));
    fireEvent.click(screen.getByRole('button', { name: 'Flip vertical' }));
    expect(onFlip.mock.calls).toEqual([['x'], ['y']]);
  });

  it('distributes_three_or_more_nodes_evenly', () => {
    const boxes = [
      { id: 2, aabb: [0, 0, 20, 20] as [number, number, number, number] },
      { id: 3, aabb: [30, 0, 20, 20] as [number, number, number, number] },
      { id: 4, aabb: [100, 0, 20, 20] as [number, number, number, number] },
    ];
    // Total span = 120, sum sizes = 60, gap = 30 -> middle node moves to x = 50 (dx = +20).
    expect(computeAlignDeltas(boxes, null, 'distributeH')).toEqual([{ id: 3, dx: 20, dy: 0 }]);
    expect(computeAlignDeltas(boxes.slice(0, 2), null, 'distributeH')).toEqual([]);
  });

  it('AlignBar_disables_distribute_below_three_and_dispatches_clicks', () => {
    const onAlign = vi.fn();
    const { rerender } = render(<AlignBar count={2} onAlign={onAlign} />);
    expect((screen.getByRole('button', { name: 'Distribute horizontal' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Align left' }));
    expect(onAlign).toHaveBeenCalledWith('left');

    rerender(<AlignBar count={3} onAlign={onAlign} />);
    const dist = screen.getByRole('button', { name: 'Distribute horizontal' }) as HTMLButtonElement;
    expect(dist.disabled).toBe(false);
    fireEvent.click(dist);
    expect(onAlign).toHaveBeenCalledWith('distributeH');
  });
});
