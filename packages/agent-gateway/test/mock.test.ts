import { describe, expect, it } from 'vitest';
import { BuiltInPlanner, type Exchange, type ToolCall } from '../src/planner.js';

const planner = new BuiltInPlanner();
const signal = new AbortController().signal;
function answered(call: ToolCall, created: number[]): Exchange {
  return { ...call, result: { kind: 'json', value: { created } } };
}

describe('deterministic offline planner', () => {
  it('builds a bouncing ball with motion, easing and visual checks', async () => {
    const prompt = 'Animate a bouncing ball';
    const history: Exchange[] = [];
    const next = async () => planner.next(prompt, history, signal);
    const shape = await next();
    expect(shape).toEqual({ name: 'create_shape', args: {
      parentId: 1, kind: 'ellipse', rect: [80, 80, 120, 120],
    } });
    history.push(answered(shape!, [2]));
    const animation = await next();
    expect(animation).toEqual({ name: 'apply_commands', args: { commands: [
      { op: 'addAnimation', name: 'Bounce', duration: 1, loop: 'loop' },
    ] } });
    history.push(answered(animation!, [6]));
    const keys = await next();
    expect(keys).toEqual({ name: 'add_keyframes', args: { animationId: 6, keyframes: [
      { id: 2, key: 'y', time: 0, value: 80 },
      { id: 2, key: 'y', time: 0.5, value: 20 },
      { id: 2, key: 'y', time: 1, value: 80 },
    ] } });
    history.push(answered(keys!, [9, 10, 11]));
    const easing = await next();
    expect(easing).toEqual({ name: 'set_interpolation', args: { ids: [9, 10, 11],
      interpolation: { type: 'cubic', x1: 0.25, y1: 0.1, x2: 0.75, y2: 0.9 } } });
    history.push(answered(easing!, []));
    const strip = await next();
    expect(strip).toEqual({ name: 'render_strip', args: {
      animation: 6, from: 0, to: 1, count: 3, width: 128, height: 128,
    } });
    history.push({ ...strip!, result: { kind: 'png', base64: 'AA==' } });
    const check = await next();
    expect(check).toEqual({ name: 'validate', args: {} });
    history.push({ ...check!, result: { kind: 'json', value: { valid: true, issues: [] } } });
    expect(await next()).toEqual({ name: 'perf_report', args: { animation: 6, time: 0.5 } });
  });

  it('stops when a draft fails validation or keyframe IDs are missing', async () => {
    const shape = answered({ name: 'create_shape', args: {} }, [2]);
    const animation = answered({ name: 'apply_commands', args: {} }, [6]);
    const keys = answered({ name: 'add_keyframes', args: {} }, []);
    await expect(planner.next('Animate a bouncing ball', [shape, animation, keys], signal))
      .rejects.toThrow('mockResultMalformed');
    const history: Exchange[] = [shape, animation, answered(keys, [9, 10, 11]),
      answered({ name: 'set_interpolation', args: {} }, []),
      { name: 'render_strip', args: {}, result: { kind: 'png', base64: 'AA==' } },
      { name: 'validate', args: {}, result: { kind: 'json', value: { valid: false, issues: ['broken'] } } }];
    await expect(planner.next('Animate a bouncing ball', history, signal)).rejects.toThrow('mockValidationFailed');
  });

  it('chooses a star pulse and rejects unsupported requests explicitly', async () => {
    expect(await planner.next('Create a pulsing star', [], signal)).toEqual({ name: 'create_shape',
      args: { parentId: 1, kind: 'star', rect: [80, 80, 120, 120] } });
    await expect(planner.next('Make something impossible', [], signal)).rejects.toThrow('unsupportedPrompt');
  });
});
