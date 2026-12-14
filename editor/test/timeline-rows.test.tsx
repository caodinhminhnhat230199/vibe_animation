// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { LiveEdit } from '../src/core/live';
import type { AnimationInfo, Command, EventInfo } from '../src/core/types';
import { Timeline } from '../src/panels/Timeline';
import { LABEL_W } from '../src/panels/timeline-model';
import { TimelineRows } from '../src/panels/TimelineRows';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const linear = { type: 'linear' } as const;
// bounce.vbie.json's animation.
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [
    { id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
      { id: 9, time: 0, value: 40, interpolation: linear }, { id: 10, time: 1, value: 160, interpolation: linear }] },
    { id: 11, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'rotation', keyframes: [
      { id: 12, time: 0, value: 0, interpolation: linear }, { id: 13, time: 1, value: 3.14, interpolation: linear }] },
  ],
  events: [],
};

/** The fake core records every call in order. */
function fakeCore() {
  const calls: unknown[] = [];
  const core = {
    apply: vi.fn((cmds: Command[]) => { calls.push(['apply', cmds]); return []; }),
    begin: () => void calls.push('begin'), commit: () => void calls.push('commit'), rollback: () => void calls.push('rollback'),
  };
  return { core, calls };
}

function setup(patch: Partial<typeof initialUi> = {}, anim = BOUNCE) {
  const { core, calls } = fakeCore();
  const ui = createStore({ ...initialUi, mode: 'animate' as const, animation: 6, selection: [2], ...patch });
  const live = new LiveEdit(core);
  const edit = (run: () => void) => run();
  const rows = (nodes: Set<number>) => <TimelineRows anim={anim} scale={600} nodes={nodes} ui={ui} live={live} edit={edit} />;
  const view = render(rows(new Set([2])));
  const key = (label: string, time: number) => screen.getByLabelText(`Keyframe ${label} ${time}s`);
  return { ui, calls, key, live, view, rerender: (nodes: Set<number>) => view.rerender(rows(nodes)) };
}

describe('TimelineRows', () => {
  afterEach(cleanup);

  it('click_and_shift_click_select_keys', () => {
    const { ui, key } = setup();
    fireEvent.click(key('y', 0));
    expect(ui.get().keys).toEqual([9]);
    expect(key('y', 0).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(key('rotation', 0), { shiftKey: true });
    expect(ui.get().keys).toEqual([9, 12]);
    fireEvent.click(key('y', 0), { shiftKey: true });
    expect(ui.get().keys).toEqual([12]);
    fireEvent.click(screen.getByLabelText('Segment y 0s'));
    expect(ui.get().keys).toEqual([9]);
    fireEvent.click(screen.getByLabelText('Keyframe rows')); // empty track
    expect(ui.get().keys).toEqual([]);
  });

  it('a_press_selects_an_unselected_key_before_its_click', () => {
    const { ui, key } = setup({ keys: [9] });
    fireEvent.pointerDown(key('rotation', 0), { pointerId: 1, button: 0, shiftKey: true });
    expect(ui.get().keys).toEqual([9, 12]);
    fireEvent.pointerUp(key('rotation', 0), { pointerId: 1 });
    fireEvent.click(key('rotation', 0), { shiftKey: true }); // already handled by the press: no toggle back
    expect(ui.get().keys).toEqual([9, 12]);
  });

  it('drag_moves_selected_keys_in_one_step', () => {
    const { calls, key } = setup({ keys: [9, 12] });
    const move = [{ op: 'moveKeyframe', ids: [9, 12], delta: 0.05 }];
    fireEvent.pointerDown(key('y', 0), { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 138 });
    fireEvent.pointerUp(key('y', 0), { pointerId: 1, clientX: 138 });
    expect(calls).toEqual(['begin', ['apply', move], 'rollback', 'begin', ['apply', move], 'commit']);

    calls.length = 0;
    fireEvent.pointerDown(key('y', 0), { pointerId: 2, button: 0, clientX: 108 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 2, buttons: 1, clientX: 138 });
    fireEvent.pointerCancel(key('y', 0), { pointerId: 2 });
    fireEvent.pointerUp(key('y', 0), { pointerId: 2, clientX: 138 }); // over: no commit
    expect(calls).toEqual(['begin', ['apply', move], 'rollback']);
  });

  it('a_lost_button_blur_or_second_pointer_cancels_the_drag', () => {
    const { calls, key } = setup({ keys: [9] });
    const drag = (id: number) => {
      fireEvent.pointerDown(key('y', 0), { pointerId: id, button: 0, clientX: 108 });
      fireEvent.pointerMove(key('y', 0), { pointerId: id, buttons: 1, clientX: 138 });
    };
    drag(1);
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 0, clientX: 150 }); // the pointer-up was lost
    drag(2);
    fireEvent.blur(window);
    drag(3);
    fireEvent.pointerDown(document.body, { pointerId: 4, button: 0 });
    expect(calls.filter((c) => typeof c === 'string')).toEqual(['begin', 'rollback', 'begin', 'rollback', 'begin', 'rollback']);
  });

  it('a_group_drag_stops_at_the_edges', () => {
    const { calls, key } = setup({ keys: [9, 10] });
    fireEvent.pointerDown(key('y', 0), { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 108 - 700 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 108 + 30 });
    fireEvent.pointerUp(key('y', 0), { pointerId: 1 });
    expect(calls).toEqual([]); // 0 and 1 already fill [0, 1]: nothing can move
    cleanup();

    const two = setup({ keys: [9, 10] }, { ...BOUNCE, duration: 2 });
    fireEvent.pointerDown(two.key('y', 0), { pointerId: 2, button: 0, clientX: 108 });
    fireEvent.pointerMove(two.key('y', 0), { pointerId: 2, buttons: 1, clientX: 108 + 900 }); // 1.5 s wanted
    fireEvent.pointerUp(two.key('y', 0), { pointerId: 2 });
    expect(two.calls.at(-2)).toEqual(['apply', [{ op: 'moveKeyframe', ids: [9, 10], delta: 1 }]]); // stops at 2 s, spacing kept
    expect(two.calls.at(-1)).toBe('commit');
  });

  it('esc_before_the_first_move_ends_the_drag', () => {
    const { calls, key } = setup({ keys: [9] });
    fireEvent.pointerDown(key('y', 0), { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 138 });
    fireEvent.pointerUp(key('y', 0), { pointerId: 1 });
    expect(calls).toEqual([]);
  });

  it('unmount_rolls_back_a_drag', () => {
    const { calls, key, live, view } = setup({ keys: [9] });
    fireEvent.pointerDown(key('y', 0), { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 138 });
    view.unmount();
    expect(calls.at(-1)).toBe('rollback');
    expect(live.open).toBe(false);
  });

  it('a_selection_change_mid_drag_stays_one_gesture', () => {
    const { ui, calls, key, live, rerender } = setup({ keys: [9] });
    fireEvent.pointerDown(key('y', 0), { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.pointerMove(key('y', 0), { pointerId: 1, buttons: 1, clientX: 138 });
    rerender(new Set([99])); // the grabbed ◆ unmounts; its hidden key leaves the selection
    expect(ui.get().keys).toEqual([]);
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 168 });
    fireEvent.pointerUp(window, { pointerId: 1 });
    expect(calls.at(-2)).toEqual(['apply', [{ op: 'moveKeyframe', ids: [9], delta: 0.1 }]]);
    expect(calls.at(-1)).toBe('commit');
    expect(live.open).toBe(false);
  });

  it('marquee_selects_keys_and_shift_adds', () => {
    const { ui } = setup({ keys: [13] });
    const rows = screen.getByLabelText('Keyframe rows');
    // From the left of both rows past t 0 (x LABEL_W + 8): keys 9 and 12.
    fireEvent.pointerDown(rows, { pointerId: 1, button: 0, clientX: LABEL_W, clientY: 2 });
    fireEvent.pointerMove(rows, { pointerId: 1, buttons: 1, clientX: LABEL_W + 20, clientY: 40 });
    expect(ui.get().keys).toEqual([9, 12]);
    fireEvent.pointerUp(rows, { pointerId: 1 });
    fireEvent.click(rows); // the click that ends a marquee keeps its selection
    expect(ui.get().keys).toEqual([9, 12]);
    fireEvent.pointerDown(rows, { pointerId: 2, button: 0, clientX: LABEL_W + 600, clientY: 2, shiftKey: true });
    fireEvent.pointerMove(rows, { pointerId: 2, buttons: 1, clientX: LABEL_W + 620, clientY: 20, shiftKey: true });
    fireEvent.pointerUp(rows, { pointerId: 2 });
    expect(ui.get().keys).toEqual([9, 12, 10]);
  });

  it('keys_past_the_duration_sit_at_the_end_and_stay_selectable', () => {
    const { ui, key } = setup({}, { ...BOUNCE, duration: 0.5 });
    const past = key('y', 1);
    expect(past.classList.contains('past')).toBe(true);
    expect(past.style.left).toBe('308px'); // xOf(0.5, 600)
    fireEvent.click(past);
    expect(ui.get().keys).toEqual([10]);
  });
});

describe('Timeline keys', () => {
  beforeEach(() => {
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

  it('delete_and_arrows_stay_in_the_timeline', () => {
    const { core } = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6, keys: [9] });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[BOUNCE]} />);
    const spy = vi.fn();
    window.addEventListener('keydown', spy);
    try {
      const root = screen.getByLabelText('Timeline');
      root.focus();
      fireEvent.keyDown(root, { key: 'Backspace' });
      expect(core.apply).toHaveBeenCalledWith([{ op: 'deleteKeyframe', ids: [9] }]);
      expect(ui.get().keys).toEqual([]);
      fireEvent.keyDown(root, { key: 'ArrowRight' });
      expect(ui.get().time).toBeCloseTo(1 / 60, 9);
      expect(spy).not.toHaveBeenCalled();

      core.apply.mockClear();
      ui.set({ keys: [9] });
      root.blur();
      fireEvent.keyDown(document.body, { key: 'Backspace' });
      expect(spy).toHaveBeenCalled();
      expect(core.apply).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener('keydown', spy);
    }
  });

  it('hidden_keys_leave_the_selection', () => {
    const { core } = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6 });
    const other = { id: 20, objectId: 30, nodeId: 30, objectType: 'Shape', key: 'x', keyframes: [
      { id: 21, time: 0, value: 0, interpolation: linear }, { id: 22, time: 1, value: 9, interpolation: linear }] };
    const anim = { ...BOUNCE, properties: [BOUNCE.properties[0], other] };
    const timeline = (nodes: Set<number>) => <Timeline core={core} ui={ui} edit={(run) => run()} anims={[anim]} nodes={nodes} />;
    const { rerender } = render(timeline(new Set([2, 30]))); // A and B selected
    const rows = screen.getByLabelText('Keyframe rows');
    fireEvent.pointerDown(rows, { pointerId: 1, button: 0, clientX: LABEL_W, clientY: 0 });
    fireEvent.pointerMove(rows, { pointerId: 1, buttons: 1, clientX: LABEL_W + 700, clientY: 48 });
    fireEvent.pointerUp(rows, { pointerId: 1 });
    expect(ui.get().keys).toEqual([9, 10, 21, 22]);
    rerender(timeline(new Set([30]))); // narrowed to B
    expect(ui.get().keys).toEqual([21, 22]);
    const root = screen.getByLabelText('Timeline');
    root.focus();
    fireEvent.keyDown(root, { key: 'Backspace' });
    expect(core.apply).toHaveBeenCalledWith([{ op: 'deleteKeyframe', ids: [21, 22] }]);
  });

  it('esc_rolls_back_a_key_drag', () => {
    const { core, calls } = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6, keys: [9] });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[BOUNCE]} />);
    const key = screen.getByLabelText('Keyframe y 0s');
    fireEvent.pointerDown(key, { pointerId: 1, button: 0, clientX: 108 });
    fireEvent.pointerMove(key, { pointerId: 1, buttons: 1, clientX: 138 });
    fireEvent.keyDown(screen.getByLabelText('Timeline'), { key: 'Escape' });
    fireEvent.pointerMove(key, { pointerId: 1, buttons: 1, clientX: 168 }); // the gesture is over
    fireEvent.pointerUp(key, { pointerId: 1, clientX: 168 });
    expect(calls).toEqual(['begin', ['apply', [{ op: 'moveKeyframe', ids: [9], delta: 0.05 }]], 'rollback']);
  });

  it('a_mouse_click_on_a_tab_leaves_arrows_stepping_frames', () => {
    const { core } = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6 });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[BOUNCE]} />);
    const tab = screen.getByRole('tab');
    tab.focus();
    fireEvent.click(tab, { detail: 1 });
    expect(document.activeElement).toBe(screen.getByLabelText('Timeline'));
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(ui.get().time).toBeCloseTo(1 / 60, 9);
  });

  it('event_keys_follow_the_timeline_rules', () => {
    vi.stubGlobal('ResizeObserver', class {
      constructor(private readonly cb: ResizeObserverCallback) {}
      observe() { this.cb([{ contentRect: { width: 316 } } as ResizeObserverEntry], this as unknown as ResizeObserver); }
      disconnect() {}
    });
    const events: EventInfo[] = [
      { id: 14, name: 'press', payload: '' },
      { id: 15, name: 'success', payload: 'done' },
    ];
    const successAnim: AnimationInfo = {
      id: 19,
      name: 'Success',
      duration: 0.5,
      loop: 'oneShot',
      speed: 1,
      properties: [],
      events: [{ id: 56, eventId: 15, time: 0.4 }],
    };
    const { core, calls } = fakeCore();
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 19, time: 0.25 });
    const view = render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[successAnim]} events={events} />);

    const diamond = screen.getByLabelText('Event key success 0.4s');
    expect(diamond).toBeTruthy();
    expect(view.container.querySelectorAll('.segment')).toHaveLength(0);

    fireEvent.click(diamond);
    expect(ui.get().keys).toEqual([56]);

    calls.length = 0;
    fireEvent.pointerDown(diamond, { pointerId: 1, button: 0, clientX: 248 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 278 });
    fireEvent.pointerUp(window, { pointerId: 1 });
    expect(calls[0]).toBe('begin');
    expect(calls[1]).toEqual(['apply', [{ op: 'moveKeyframe', ids: [56], delta: expect.closeTo(0.05, 9) }]]);
    expect(calls[2]).toBe('rollback');
    expect(calls[3]).toBe('begin');
    expect(calls[4]).toEqual(['apply', [{ op: 'moveKeyframe', ids: [56], delta: expect.closeTo(0.05, 9) }]]);
    expect(calls[5]).toBe('commit');

    calls.length = 0;
    fireEvent.pointerDown(diamond, { pointerId: 1, button: 0, clientX: 248 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 500 });
    fireEvent.pointerUp(window, { pointerId: 1 });
    expect(calls.at(-2)).toEqual(['apply', [{ op: 'moveKeyframe', ids: [56], delta: expect.closeTo(0.1, 9) }]]);
    expect(calls.at(-1)).toBe('commit');

    const root = screen.getByLabelText('Timeline');
    root.focus();
    fireEvent.keyDown(root, { key: 'Backspace' });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'deleteKeyframe', ids: [56] }]);

    const addSel = screen.getByLabelText('Add event key') as HTMLSelectElement;
    addSel.focus();
    fireEvent.change(addSel, { target: { value: '14' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'addEventKey', animationId: 19, eventId: 14, time: 0.25 }]);
    expect(document.activeElement).not.toBe(addSel);
  });
});
