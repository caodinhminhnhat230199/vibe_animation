// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clipText, readClip } from '../src/io/clipboard';
import { Timeline } from '../src/panels/Timeline';
import { LABEL_W, PAD } from '../src/panels/timeline-model';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { SelectTool } from '../src/tools/select';
import { ShapeTool } from '../src/tools/shape';
import type { AnimationInfo, Command } from '../src/core/types';

const linear = { type: 'linear' } as const;
const ANIM: AnimationInfo = {
  id: 6,
  name: 'Idle',
  duration: 1,
  loop: 'loop',
  speed: 1,
  properties: [
    {
      id: 8,
      objectId: 2,
      nodeId: 2,
      objectType: 'Shape',
      key: 'x',
      keyframes: [
        { id: 9, time: 0, value: 0, interpolation: linear },
        { id: 10, time: 0.5, value: 100, interpolation: linear },
      ],
    },
    {
      id: 11,
      objectId: 2,
      nodeId: 2,
      objectType: 'Shape',
      key: 'y',
      keyframes: [
        { id: 12, time: 0, value: 0, interpolation: linear },
        { id: 13, time: 0.5, value: 50, interpolation: linear },
      ],
    },
  ],
  events: [],
};

describe('T-23 Dope Sheet, Alt-Stretch, Work Area, Clipboard, Continuous Rotation & Target', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(private readonly cb: ResizeObserverCallback) {}
        observe() {
          this.cb([{ contentRect: { width: 616 } } as ResizeObserverEntry], this as unknown as ResizeObserver);
        }
        disconnect() {}
      },
    );
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('toggles Dope Sheet summary rows, selects aggregated keyframes, and collapses children', () => {
    const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
    const core = { apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6 });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[ANIM]} nodes={new Set([2])} />);

    fireEvent.click(screen.getByLabelText('Dope sheet'));
    expect(ui.get().dopeSheet).toBe(true);

    // Clicking summary diamond at 0s selects both keyframe 9 and 12.
    const sum0 = screen.getByLabelText('Summary Node #2 0s');
    fireEvent.click(sum0);
    expect(ui.get().keys).toEqual([9, 12]);

    // Collapsing Node #2 hides individual property keyframes while retaining summary row.
    fireEvent.click(screen.getByLabelText('Collapse Node #2'));
    expect(screen.queryByLabelText('Keyframe x 0s')).toBeNull();
    expect(screen.getByLabelText('Summary Node #2 0.5s')).not.toBeNull();
  });

  it('Alt-drag scales selected keyframes around opposite anchor', () => {
    const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
    const core = { apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6, keys: [9, 10] });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[ANIM]} nodes={new Set([2])} />);

    const k10 = screen.getByLabelText('Keyframe x 0.5s');
    fireEvent.pointerDown(k10, { pointerId: 1, button: 0, altKey: true, clientX: LABEL_W + PAD + 300 });
    fireEvent.pointerMove(k10, { pointerId: 1, buttons: 1, clientX: LABEL_W + PAD + 450 });
    fireEvent.pointerUp(k10, { pointerId: 1 });

    expect(core.begin).toHaveBeenCalledTimes(2);
    expect(core.rollback).toHaveBeenCalledTimes(1);
    expect(core.commit).toHaveBeenCalledTimes(1);
    expect(apply).toHaveBeenLastCalledWith([
      { op: 'scaleKeyframes', ids: [9, 10], anchor: 0, factor: expect.closeTo(1.5, 2) },
    ]);
  });

  it('toggles and drags Work Area sliders on the Timeline ruler', () => {
    const core = { apply: vi.fn(() => []), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const ui = createStore<UiState>({ ...initialUi, mode: 'animate', animation: 6 });
    render(<Timeline core={core} ui={ui} edit={(run) => run()} anims={[ANIM]} />);

    fireEvent.click(screen.getByLabelText('Work area'));
    expect(ui.get().workAreas?.[6]?.start).toBeCloseTo(0.25, 2);
    expect(ui.get().workAreas?.[6]?.end).toBeCloseTo(0.75, 2);

    const ruler = screen.getByLabelText('Ruler');
    vi.spyOn(ruler, 'getBoundingClientRect').mockReturnValue({
      left: 0, top: 0, width: 616, height: 24, right: 616, bottom: 24, x: 0, y: 0, toJSON: () => '',
    });
    const endHandle = screen.getByRole('slider', { name: 'Work Area End' });
    fireEvent.pointerDown(endHandle, { pointerId: 1, button: 0, clientX: PAD + 450 });
    fireEvent.pointerMove(ruler, { pointerId: 1, buttons: 1, clientX: PAD + 540 });
    fireEvent.pointerUp(ruler, { pointerId: 1 });
    expect(ui.get().workAreas?.[6]?.end).toBeCloseTo(0.9, 2);
  });

  it('unwraps continuous rotate drag past 180° into multi-step transform commands', () => {
    const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
    const core = {
      hitTest: () => null,
      inRect: () => [],
      bounds: () => ({
        aabb: [90, 90, 20, 20] as [number, number, number, number],
        obb: {
          corners: [
            [90, 90],
            [110, 90],
            [110, 110],
            [90, 110],
          ] as [[number, number], [number, number], [number, number], [number, number]],
          width: 20,
          height: 20,
          rotation: 0,
        },
      }),
      path: () => ({ world: null, paths: [] }),
      snapTargets: () => [],
      apply,
      begin: vi.fn(),
      commit: vi.fn(),
      rollback: vi.fn(),
    };
    const ui = createStore<UiState>({ ...initialUi, selection: [2] });
    const tool = new SelectTool(core, ui);
    // Start outside corner [110, 90] between 6 and 16 px -> rotate handle around center [100, 100].
    tool.down({ x: 117, y: 83, shift: false, alt: false, mod: false, down: true });
    // Orbit around center in ~90 deg steps past 270 deg so net delta > 180 deg.
    tool.move({ x: 117, y: 117, shift: false, alt: false, mod: false, down: true });
    tool.move({ x: 83, y: 117, shift: false, alt: false, mod: false, down: true });
    tool.move({ x: 83, y: 83, shift: false, alt: false, mod: false, down: true });
    tool.up();

    const lastCmds = apply.mock.calls.at(-1)?.[0] as Command[];
    expect(lastCmds.length).toBeGreaterThanOrEqual(2);
    expect(lastCmds.every((c) => c.op === 'transform')).toBe(true);
  });

  it('places ShapeTool creations into a uniquely selected posed Group', () => {
    const apply = vi.fn(() => [99]);
    const core = {
      artboard: () => ({ id: 1, name: 'Artboard', width: 400, height: 400 }),
      tree: () => ({
        id: 1,
        type: 'Artboard',
        name: 'Artboard',
        children: [{ id: 5, type: 'Group', name: 'PosedGroup', children: [] }],
      }),
      path: () => ({ world: [1, 0, 0, 1, 100, 50] as [number, number, number, number, number, number], paths: [] }),
      snapTargets: () => [],
      apply,
      begin: vi.fn(),
      commit: vi.fn(),
      rollback: vi.fn(),
    };
    const ui = createStore<UiState>({ ...initialUi, tool: 'rect', selection: [5] });
    const tool = new ShapeTool(core, ui, 'rect');
    tool.down({ x: 130, y: 80, shift: false, alt: false, mod: false, down: true });
    tool.up();

    expect(apply).toHaveBeenCalledWith([
      { op: 'addShape', parentId: 5, kind: 'rect', rect: [30, 30, 100, 100] },
    ]);
  });

  it('roundtrips keyframe clipboard payloads', () => {
    const payload = clipText({
      vbie: 'keyframes',
      version: 1,
      keyframes: [{ targetId: 2, key: 'x', offset: 0, value: 42, interpolation: linear }],
    });
    expect(readClip(payload)).toEqual({
      kind: 'keyframes',
      keyframes: [{ targetId: 2, key: 'x', offset: 0, value: 42, interpolation: linear }],
    });
  });
});
