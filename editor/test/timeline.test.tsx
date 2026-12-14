// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AnimationInfo, Command } from '../src/core/types';
import { Timeline } from '../src/panels/Timeline';
import { createStore } from '../src/store/store';
import { initialUi } from '../src/store/ui';

// bounce.vbie.json's animation (Call 10 snapshot).
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [{
    id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } },
      { id: 10, time: 1, value: 160, interpolation: { type: 'linear' } },
    ],
  }],
  events: [],
};

const SPIN: AnimationInfo = { id: 20, name: 'Spin', duration: 0.5, loop: 'loop', speed: 1, properties: [], events: [] };

function setup(patch: Partial<typeof initialUi> = {}, anims = [BOUNCE]) {
  const apply = vi.fn((cmds: Command[]) => cmds.map(() => 12));
  const core = { apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
  const ui = createStore({ ...initialUi, mode: 'animate' as const, animation: 6, ...patch });
  const edit = (run: () => void) => run();
  const view = render(<Timeline core={core} ui={ui} edit={edit} anims={anims} />);
  const type = (name: string, text: string) => {
    const input = screen.getByRole('textbox', { name });
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: 'Enter' });
  };
  return { apply, ui, view, type };
}

describe('Timeline', () => {
  beforeEach(() => {
    // The track measures 616 px (scale 600 px/s for 1 s).
    vi.stubGlobal('ResizeObserver', class {
      constructor(private readonly cb: ResizeObserverCallback) {}
      observe() { this.cb([{ contentRect: { width: 616 } } as ResizeObserverEntry], this as unknown as ResizeObserver); }
      disconnect() {}
    });
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('tabs_create_rename_delete', () => {
    const { apply, ui } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Add animation' }));
    expect(apply).toHaveBeenLastCalledWith([{ op: 'addAnimation', duration: 1 }]);
    expect(ui.get().animation).toBe(12);

    ui.set({ animation: 6 });
    fireEvent.doubleClick(screen.getByText('Bounce'));
    const input = screen.getByRole('textbox', { name: 'Animation name' });
    fireEvent.change(input, { target: { value: 'Spin' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'name', value: 'Spin' }]);

    apply.mockClear();
    fireEvent.doubleClick(screen.getByText('Bounce'));
    const again = screen.getByRole('textbox', { name: 'Animation name' });
    fireEvent.change(again, { target: { value: 'Nope' } });
    fireEvent.keyDown(again, { key: 'Escape' });
    expect(apply).not.toHaveBeenCalled();
    expect(screen.queryByRole('textbox', { name: 'Animation name' })).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Delete animation Bounce' }));
    expect(apply).toHaveBeenLastCalledWith([{ op: 'deleteAnimation', id: 6 }]);
  });

  it('an_unnamed_animation_gets_a_visible_tab', () => {
    setup({}, [{ ...BOUNCE, name: '' }]);
    expect(screen.getByRole('tab', { name: 'Untitled #6' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Delete animation Untitled #6' })).toBeTruthy();
  });

  it('fields_edit_the_animation', () => {
    const { apply, type } = setup();
    type('Duration', '2');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'duration', value: 2 }]);
    const loop = screen.getByRole('combobox', { name: 'Loop' });
    loop.focus();
    fireEvent.change(loop, { target: { value: 'loop' } });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'loop', value: 'loop' }]);
    expect(document.activeElement).not.toBe(loop);
    type('Duration', '0.51');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'duration', value: 31 / 60 }]); // on the frame grid
    type('Duration', '0.001');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'duration', value: 1 / 60 }]);
    type('Speed', '0.5');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 6, key: 'speed', value: 0.5 }]);
  });

  it('ruler_drag_moves_the_playhead', () => {
    const { apply, ui } = setup({ playing: true, time: 0.2 });
    const ruler = screen.getByLabelText('Ruler');
    fireEvent.pointerDown(ruler, { clientX: 310, pointerId: 1, button: 0 });
    expect(ui.get()).toMatchObject({ time: 0.5, playing: false });
    fireEvent.pointerMove(ruler, { clientX: 10000, pointerId: 1, buttons: 1 });
    expect(ui.get().time).toBe(1);
    fireEvent.pointerUp(ruler, { clientX: 10000, pointerId: 1 });
    fireEvent.pointerMove(ruler, { clientX: 8, pointerId: 1, buttons: 0 }); // released: no longer scrubs
    expect(ui.get().time).toBe(1);
    expect(apply).not.toHaveBeenCalled(); // the playhead is UI state only
  });

  it('a_lost_button_or_blur_ends_the_ruler_drag', () => {
    const { ui } = setup();
    const ruler = screen.getByLabelText('Ruler');
    fireEvent.pointerDown(ruler, { clientX: 310, pointerId: 1, button: 0 });
    fireEvent.pointerMove(ruler, { clientX: 400, pointerId: 1, buttons: 0 }); // the pointer-up was lost
    expect(ui.get().time).toBe(0.5);
    fireEvent.pointerMove(ruler, { clientX: 400, pointerId: 1, buttons: 1 });
    expect(ui.get().time).toBe(0.5);
    fireEvent.pointerDown(ruler, { clientX: 310, pointerId: 2, button: 0 });
    fireEvent.blur(window);
    fireEvent.pointerMove(ruler, { clientX: 400, pointerId: 2, buttons: 1 });
    expect(ui.get().time).toBe(0.5);
  });

  it('a_tab_click_selects_clamps_and_keeps_keys_only_on_the_same_tab', () => {
    const { ui } = setup({ time: 0.8, keys: [9] }, [BOUNCE, SPIN]);
    fireEvent.click(screen.getByText('Bounce')); // already selected
    expect(ui.get()).toMatchObject({ animation: 6, time: 0.8, keys: [9] });
    fireEvent.click(screen.getByText('Spin'));
    expect(ui.get()).toMatchObject({ animation: 20, time: 0.5, keys: [] });
  });

  it('tabs_rove_with_arrows_without_stepping_frames', () => {
    const { ui } = setup({ time: 0.5 }, [BOUNCE, SPIN]);
    const [bounce, spin] = screen.getAllByRole('tab');
    expect([bounce.tabIndex, spin.tabIndex]).toEqual([0, -1]);
    const spy = vi.fn();
    window.addEventListener('keydown', spy);
    try {
      bounce.focus();
      fireEvent.keyDown(bounce, { key: 'ArrowRight' });
      expect(ui.get()).toMatchObject({ animation: 20, time: 0.5 });
      expect(document.activeElement).toBe(spin);
      fireEvent.keyDown(spin, { key: 'ArrowRight' }); // wraps
      expect(ui.get().animation).toBe(6);
      expect(spy).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener('keydown', spy);
    }
  });

  it('arrows_never_reach_the_canvas_without_an_animation', () => {
    const { ui } = setup({ animation: null }, []);
    const spy = vi.fn();
    window.addEventListener('keydown', spy);
    try {
      fireEvent.keyDown(screen.getByLabelText('Timeline'), { key: 'ArrowRight' });
      expect(spy).not.toHaveBeenCalled();
      expect(ui.get().time).toBe(0);
    } finally {
      window.removeEventListener('keydown', spy);
    }
  });

  it('play_button_toggles', () => {
    const { ui } = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    expect(ui.get().playing).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
    expect(ui.get().playing).toBe(false);
  });

  it('arrows_step_frames_when_focused', () => {
    const { ui } = setup();
    const spy = vi.fn();
    window.addEventListener('keydown', spy);
    try {
      const root = screen.getByLabelText('Timeline');
      root.focus();
      fireEvent.keyDown(root, { key: 'ArrowRight' });
      expect(ui.get().time).toBeCloseTo(1 / 60, 9);
      fireEvent.keyDown(root, { key: 'ArrowLeft' });
      expect(ui.get().time).toBe(0);
      expect(spy).not.toHaveBeenCalled();
      // Typing in a field moves the caret, not the playhead.
      fireEvent.keyDown(screen.getByRole('textbox', { name: 'Duration' }), { key: 'ArrowRight' });
      expect(ui.get().time).toBe(0);
    } finally {
      window.removeEventListener('keydown', spy);
    }
  });
});
