import { describe, expect, it, vi } from 'vitest';
import { appendLog, pointerKinds, stepPreview } from '../src/app/preview';
import { POINTER, type PlayEvent } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

describe('preview', () => {
  it('pointer_kinds', () => {
    expect(pointerKinds({ type: 'pointerdown', button: 0, isPrimary: true, pointerType: 'mouse' })).toEqual([POINTER.down]);
    expect(pointerKinds({ type: 'pointerdown', button: 2, isPrimary: true, pointerType: 'mouse' })).toEqual([]);
    expect(pointerKinds({ type: 'pointerdown', button: 0, isPrimary: false, pointerType: 'mouse' })).toEqual([]);
    expect(pointerKinds({ type: 'pointerup', button: 0, isPrimary: true, pointerType: 'touch' })).toEqual([POINTER.up, POINTER.leave]);
    expect(pointerKinds({ type: 'pointerup', button: 0, isPrimary: true, pointerType: 'mouse' })).toEqual([POINTER.up]);
    expect(pointerKinds({ type: 'pointermove', button: 0, isPrimary: true, pointerType: 'mouse' })).toEqual([POINTER.move]);
    expect(pointerKinds({ type: 'pointerleave', button: 0, isPrimary: true, pointerType: 'mouse' })).toEqual([POINTER.leave]);
    expect(pointerKinds({ type: 'pointercancel', button: 0, isPrimary: true, pointerType: 'touch' })).toEqual([POINTER.leave]);
  });

  it('append_log', () => {
    const empty: PlayEvent[] = [];
    expect(appendLog(empty, [])).toBe(empty);

    const events = Array.from({ length: 60 }, (_, i) => ({ name: `e${i}`, payload: `${i}` }));
    const kept = appendLog([], events);
    expect(kept).toHaveLength(50);
    expect(kept[0]).toEqual({ name: 'e10', payload: '10' });
    expect(kept.at(-1)).toEqual({ name: 'e59', payload: '59' });
  });

  it('step_preview', () => {
    const ui = createStore<UiState>({ ...initialUi, preview: true });
    let pending: PlayEvent[] = [{ name: 'press', payload: '' }];
    const core = {
      playAdvance: vi.fn(() => true),
      playEvents: vi.fn(() => {
        const out = pending;
        pending = [];
        return out;
      }),
    };

    stepPreview(core, ui, 0.016);
    expect(core.playAdvance).toHaveBeenCalledWith(0.016);
    expect(ui.get().log).toEqual([{ name: 'press', payload: '' }]);

    const before = ui.get().log;
    stepPreview(core, ui, 0.016);
    expect(ui.get().log).toBe(before);
  });
});
