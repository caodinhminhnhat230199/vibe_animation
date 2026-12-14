import { describe, expect, it } from 'vitest';
import { pause, poseOf, pruneAnimation, snap, stepFrame } from '../src/app/animate';
import type { AnimationInfo } from '../src/core/types';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const anim = (id: number, duration: number, keys: number[]): AnimationInfo => ({
  id, name: `A${id}`, duration, loop: 'oneShot', speed: 1,
  properties: [{ id: 100, objectId: 2, nodeId: 2, objectType: 'Rect', key: 'x',
    keyframes: keys.map((k) => ({ id: k, time: 0, value: 0, interpolation: { type: 'linear' } })) }],
  events: [],
});

describe('animate', () => {
  it('pose_of_follows_mode_and_animation', () => {
    expect(poseOf({ ...initialUi, animation: 6, time: 0.5 })).toBeNull();
    expect(poseOf({ ...initialUi, mode: 'animate', animation: 6, time: 0.5 })).toEqual({ animation: 6, time: 0.5 });
    expect(poseOf({ ...initialUi, mode: 'animate', animation: null })).toBeNull();
  });

  it('prune_animation_after_undo', () => {
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 9, time: 3, keys: [5, 7], playing: true });
    pruneAnimation(ui, [anim(6, 1, [5])]);
    expect(ui.get()).toMatchObject({ animation: 6, time: 1, keys: [5], playing: true });

    const withEvents: AnimationInfo = { ...anim(6, 1, [5]), events: [{ id: 56, eventId: 15, time: 0.4 }] };
    ui.set({ keys: [56, 999] });
    pruneAnimation(ui, [withEvents]);
    expect(ui.get().keys).toEqual([56]);

    pruneAnimation(ui, []);
    expect(ui.get()).toMatchObject({ animation: null, time: 0, keys: [], playing: false, mode: 'design' }); // ruling: back to Design
    const before = ui.get();
    pruneAnimation(ui, []);
    expect(ui.get()).toBe(before); // nothing to prune: no notification
  });

  it('step_frame_snaps_and_clamps', () => {
    expect(stepFrame(0.5, 1, 1)).toBeCloseTo(0.516667, 6);
    expect(stepFrame(0.004, -1, 1)).toBe(0);
    expect(stepFrame(0.99, 1, 1)).toBe(1);
    expect(snap(0.0085)).toBeCloseTo(1 / 60, 9);
  });

  it('pause_snaps_the_playhead_to_the_grid', () => {
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6, time: 0.4873, playing: true });
    pause(ui, () => [anim(6, 1, [])]);
    expect(ui.get()).toMatchObject({ playing: false, time: 29 / 60 });
    ui.set({ time: 0.998, playing: true });
    pause(ui, () => [anim(6, 0.999, [])]); // snaps to 1 s, past the end
    expect(ui.get().time).toBe(0.999);
    ui.set({ time: 0.4873 });
    const before = ui.get();
    pause(ui, () => { throw new Error('not asked when not playing'); });
    expect(ui.get()).toBe(before);
    ui.set({ playing: true });
    pause(ui); // no animations known: on the grid only
    expect(ui.get().time).toBe(29 / 60);
  });
});
