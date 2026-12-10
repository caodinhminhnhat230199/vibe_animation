import { describe, expect, it, vi } from 'vitest';
import { renderFrame } from '../src/viewport/render';

/** Records every call and property write in order. */
function recorder() {
  const calls: unknown[][] = [];
  const ctx = new Proxy({} as Record<string, unknown>, {
    get: (_, k: string) => (...args: unknown[]) => void calls.push([k, ...args]),
    set: (_, k: string, v) => (calls.push([`${k}=`, v]), true),
  });
  return { calls, ctx: ctx as unknown as CanvasRenderingContext2D };
}

describe('renderFrame', () => {
  it('render_clips_to_artboard_before_replay', () => {
    const { calls, ctx } = recorder();
    const replayer = { replay: vi.fn(() => void calls.push(['replay'])) };
    const overlay = vi.fn(() => void calls.push(['overlay']));
    renderFrame(ctx, { width: 300, height: 150, dpr: 2, camera: { x: 10, y: 20, zoom: 0.5 }, artboard: { width: 200, height: 100 }, cmds: [], replayer, overlay });
    expect(calls).toEqual([
      ['setTransform', 1, 0, 0, 1, 0, 0],
      ['fillStyle=', '#1e1e1e'],
      ['fillRect', 0, 0, 600, 300],
      ['setTransform', 1, 0, 0, 1, 20, 40],
      ['fillStyle=', '#ffffff'],
      ['fillRect', 0, 0, 200, 100],
      ['save'],
      ['beginPath'],
      ['rect', 0, 0, 200, 100],
      ['clip'],
      ['replay'],
      ['restore'],
      ['setTransform', 2, 0, 0, 2, 0, 0],
      ['overlay'],
    ]);
    expect(replayer.replay.mock.calls[0]).toEqual([expect.anything(), []]);
    expect((replayer.replay.mock.calls[0] as unknown[])[0]).toBe(ctx);
    expect((overlay.mock.calls[0] as unknown[])[0]).toBe(ctx);
  });

  it('render_without_artboard_paints_canvas_only', () => {
    const { calls, ctx } = recorder();
    const replayer = { replay: vi.fn() };
    const overlay = vi.fn(() => void calls.push(['overlay']));
    renderFrame(ctx, { width: 300, height: 150, dpr: 1, camera: { x: 0, y: 0, zoom: 1 }, artboard: null, cmds: [], replayer, overlay });
    expect(replayer.replay).not.toHaveBeenCalled();
    expect(calls).toEqual([
      ['setTransform', 1, 0, 0, 1, 0, 0],
      ['fillStyle=', '#1e1e1e'],
      ['fillRect', 0, 0, 300, 150],
      ['setTransform', 1, 0, 0, 1, 0, 0],
      ['overlay'],
    ]);
  });
});
