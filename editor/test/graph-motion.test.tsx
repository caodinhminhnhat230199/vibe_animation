// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LiveEdit } from '../src/core/live';
import type { AnimationInfo, Command } from '../src/core/types';
import { PRO_PRESETS, projectSpeedCurve, projectValueCurve, sampleInterpolation } from '../src/panels/graph';
import { GraphEditor } from '../src/panels/GraphEditor';
import { onionFrameTimes } from '../src/viewport/onion_skin';
import { drawMotionPath } from '../src/viewport/overlay';

const ANIM: AnimationInfo = {
  id: 6,
  name: 'Bounce',
  duration: 1,
  loop: 'loop',
  speed: 1,
  properties: [
    {
      id: 8,
      objectId: 2,
      nodeId: 2,
      objectType: 'Shape',
      key: 'y',
      keyframes: [
        { id: 9, time: 0, value: 0, interpolation: { type: 'cubic', x1: 0.25, y1: 0.1, x2: 0.25, y2: 1 } },
        { id: 10, time: 1, value: 100, interpolation: { type: 'linear' } },
      ],
    },
  ],
  events: [],
};

describe('T-24 Graph Editor, Pro Presets, Onion Skinning & Motion Paths', () => {
  afterEach(cleanup);

  it('provides pro presets and accurate value/speed curve projections', () => {
    expect(PRO_PRESETS.map((p) => p.label)).toEqual([
      'Ease Out Expo',
      'Back Out',
      'Spring Snappy',
      'Spring Bouncy',
    ]);
    expect(sampleInterpolation({ type: 'linear' }, 0.5)).toBeCloseTo(0.5, 5);
    expect(sampleInterpolation({ type: 'hold' }, 0.5)).toBe(0);
    expect(sampleInterpolation(PRO_PRESETS[0].interpolation, 0.5)).toBeGreaterThan(0.8);

    const valCurve = projectValueCurve(ANIM.properties[0], ANIM.duration, 11);
    expect(valCurve).toHaveLength(11);
    expect(valCurve[0].value).toBeCloseTo(0, 4);
    expect(valCurve[10].value).toBeCloseTo(100, 4);

    const speedCurve = projectSpeedCurve(ANIM.properties[0], ANIM.duration, 11);
    expect(speedCurve).toHaveLength(11);
    expect(speedCurve.some((p) => p.value > 0)).toBe(true);
  });

  it('renders expandable Value/Speed Graph Editor with preset apply and handle drag', () => {
    const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
    const core = { apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const live = new LiveEdit(core);
    render(<GraphEditor anim={ANIM} keys={[9]} live={live} edit={(run) => run()} />);

    fireEvent.click(screen.getByLabelText('Expand graph'));
    expect(screen.getByLabelText('Graph editor').className).toContain('expanded');

    fireEvent.click(screen.getByLabelText('Graph mode value'));
    expect(screen.getByLabelText('Value graph')).not.toBeNull();

    fireEvent.click(screen.getByLabelText('Graph mode speed'));
    expect(screen.getByLabelText('Speed graph')).not.toBeNull();

    fireEvent.click(screen.getByText('Spring Bouncy'));
    expect(apply).toHaveBeenLastCalledWith([
      {
        op: 'setInterpolation',
        ids: [9],
        interpolation: { type: 'spring', mass: 1, stiffness: 220, damping: 12 },
      },
    ]);

    fireEvent.click(screen.getByLabelText('Graph mode curve'));
    const h1 = screen.getByLabelText('Handle 1');
    fireEvent.pointerDown(h1, { pointerId: 1, button: 0, clientX: 50, clientY: 140 });
    fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientX: 80, clientY: 100 });
    fireEvent.pointerUp(window, { pointerId: 1 });
    expect(core.begin).toHaveBeenCalled();
    expect(core.commit).toHaveBeenCalled();
  });

  it('computes blue/green Onion Skin frame timestamps within duration bounds', () => {
    const atMid = onionFrameTimes(0.5, 1.0);
    expect(atMid.map((g) => g.offset)).toEqual([-2, -1, 1, 2]);
    expect(atMid.slice(0, 2).every((g) => g.tint === '#3b82f6')).toBe(true);
    expect(atMid.slice(2, 4).every((g) => g.tint === '#22c55e')).toBe(true);

    const atStart = onionFrameTimes(0.0, 1.0);
    expect(atStart.map((g) => g.offset)).toEqual([1, 2]);
  });

  it('draws Motion Path trajectory spline and keyframe markers onto Canvas2D', () => {
    const ctx = {
      save: vi.fn(),
      restore: vi.fn(),
      setLineDash: vi.fn(),
      beginPath: vi.fn(),
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      stroke: vi.fn(),
      arc: vi.fn(),
      fill: vi.fn(),
      lineWidth: 1,
      strokeStyle: '',
      fillStyle: '',
    } as unknown as CanvasRenderingContext2D;

    drawMotionPath(
      ctx,
      {
        animationId: 6,
        nodeId: 2,
        duration: 1,
        samples: [
          { time: 0, x: 100, y: 40 },
          { time: 0.5, x: 100, y: 120 },
          { time: 1, x: 100, y: 160 },
        ],
        keyframes: [
          { time: 0, x: 100, y: 40, keyXId: null, keyYId: 9 },
          { time: 1, x: 100, y: 160, keyXId: null, keyYId: 10 },
        ],
      },
      { x: 0, y: 0, zoom: 1 },
    );

    expect(ctx.moveTo).toHaveBeenCalledWith(100, 40);
    expect(ctx.lineTo).toHaveBeenCalledWith(100, 160);
    expect(ctx.arc).toHaveBeenCalledTimes(5); // 3 sample points + 2 keyframe markers
  });
});
