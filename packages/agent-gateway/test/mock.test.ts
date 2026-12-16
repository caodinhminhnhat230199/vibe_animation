import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { BuiltInPlanner, type Exchange, type ToolCall } from '../src/planner.js';
import { validAnimatedStrip, validPng } from '../src/png.js';

const planner = new BuiltInPlanner();
const signal = new AbortController().signal;
const png = readFileSync(new URL('../../../fixtures/golden-img/bounce/t0000.png', import.meta.url))
  .toString('base64');
const wasm = readFileSync(new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url));
let movingStrip = '';
let staticStrip = '';
let blankStrip = '';
let blankFrame = '';
let staticFrame = '';
beforeAll(async () => {
  const core = await EditorCore.create(wasm);
  try {
    const options = { from: 0, to: 1, count: 3, width: 128, height: 128 };
    blankFrame = Buffer.from(core.renderFrame(128, 128)).toString('base64');
    blankStrip = Buffer.from(core.renderStrip(options)).toString('base64');
    const [shape] = core.apply([{ op: 'addShape', parentId: 1, kind: 'ellipse', rect: [80, 80, 120, 120] }]);
    staticFrame = Buffer.from(core.renderFrame(128, 128)).toString('base64');
    staticStrip = Buffer.from(core.renderStrip(options)).toString('base64');
    const [animation] = core.apply([{ op: 'addAnimation', name: 'Bounce', duration: 1, loop: 'loop' }]);
    if (shape === undefined || animation === undefined) throw new Error('missing tool IDs');
    core.apply([{ op: 'setKeyframe', animationId: animation, id: shape, key: 'y', time: 0, value: 80 },
      { op: 'setKeyframe', animationId: animation, id: shape, key: 'y', time: 0.5, value: 20 },
      { op: 'setKeyframe', animationId: animation, id: shape, key: 'y', time: 1, value: 80 }]);
    movingStrip = Buffer.from(core.renderStrip({ ...options, animation })).toString('base64');
  } finally { core.free(); }
});
function answered(call: ToolCall, created: number[]): Exchange {
  return { ...call, result: { kind: 'json', value: { created } } };
}
const summary: Exchange = { name: 'get_document_summary', args: {}, result: { kind: 'json', value: {
  artboards: [{ id: 1, width: 400, height: 400 }],
} } };

describe('deterministic offline planner', () => {
  it('bounds PNG decoding and checks chunk integrity', () => {
    expect(validPng(png)).toBe(true);
    const corrupt = Buffer.from(png, 'base64');
    corrupt[35] = (corrupt[35] ?? 0) ^ 1;
    expect(validPng(corrupt.toString('base64'))).toBe(false);
    expect(validPng('A'.repeat(8 * 1024 * 1024 + 4))).toBe(false);
  });

  it('requires visible content and changed pixels in the correct strip dimensions', () => {
    expect(validAnimatedStrip(movingStrip)).toBe(true);
    expect(validAnimatedStrip(staticStrip)).toBe(false);
    expect(validAnimatedStrip(blankStrip)).toBe(false);
    expect(validAnimatedStrip(png)).toBe(false);
  });

  it('builds a bouncing ball with motion, easing and visual checks', async () => {
    const prompt = 'Animate a bouncing ball';
    const history: Exchange[] = [];
    const next = async () => planner.next(prompt, history, signal);
    expect(await next()).toEqual({ name: 'get_document_summary', args: {} });
    history.push(summary);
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
    history.push({ ...strip!, result: { kind: 'png', base64: movingStrip } });
    const check = await next();
    expect(check).toEqual({ name: 'validate', args: {} });
    history.push({ ...check!, result: { kind: 'json', value: { valid: true, issues: [] } } });
    const perf = await next();
    expect(perf).toEqual({ name: 'perf_report', args: { animation: 6, time: 0.5 } });
    history.push({ ...perf!, result: { kind: 'json', value: { drawListBytes: 114, drawCalls: 1 } } });
    expect(await next()).toBeNull();
  });

  it('stops when a draft fails validation or keyframe IDs are missing', async () => {
    const shape = answered({ name: 'create_shape', args: {} }, [2]);
    const animation = answered({ name: 'apply_commands', args: {} }, [6]);
    const keys = answered({ name: 'add_keyframes', args: {} }, []);
    await expect(planner.next('Animate a bouncing ball', [summary, shape, animation, keys], signal))
      .rejects.toThrow('mockResultMalformed');
    const history: Exchange[] = [summary, shape, animation, answered(keys, [9, 10, 11]),
      answered({ name: 'set_interpolation', args: {} }, []),
      { name: 'render_strip', args: {}, result: { kind: 'png', base64: 'AA==' } },
      { name: 'validate', args: {}, result: { kind: 'json', value: { valid: false, issues: ['broken'] } } }];
    await expect(planner.next('Animate a bouncing ball', history, signal)).rejects.toThrow('mockValidationFailed');
    const oversizedId = answered({ name: 'create_shape', args: {} }, [0x1_0000_0000]);
    await expect(planner.next('Animate a bouncing ball', [summary, oversizedId], signal))
      .rejects.toThrow('mockResultMalformed');
  });

  it('rejects failed easing, fake PNG and empty performance reports', async () => {
    const base: Exchange[] = [
      summary,
      answered({ name: 'create_shape', args: {} }, [2]),
      answered({ name: 'apply_commands', args: {} }, [6]),
      answered({ name: 'add_keyframes', args: {} }, [9, 10, 11]),
    ];
    const failedEasing: Exchange = { name: 'set_interpolation', args: {}, result: { error: 'badCommand' } };
    await expect(planner.next('Animate a bouncing ball', [...base, failedEasing], signal))
      .rejects.toThrow('mockResultMalformed');
    const easing = answered({ name: 'set_interpolation', args: {} }, []);
    const fakeImage: Exchange = { name: 'render_strip', args: {}, result: { kind: 'png', base64: 'AA==' } };
    await expect(planner.next('Animate a bouncing ball', [...base, easing, fakeImage], signal))
      .rejects.toThrow('mockImageInvalid');
    const validImage: Exchange = { ...fakeImage, result: { kind: 'png', base64: movingStrip } };
    const valid = { name: 'validate', args: {}, result: { kind: 'json', value: { valid: true } } };
    const emptyPerf = { name: 'perf_report', args: {}, result: { kind: 'json', value: { drawListBytes: 0, drawCalls: 0 } } };
    await expect(planner.next('Animate a bouncing ball', [...base, easing, validImage, valid, emptyPerf], signal))
      .rejects.toThrow('mockPerfInvalid');
  });

  it('chooses a star pulse and rejects unsupported requests explicitly', async () => {
    expect(await planner.next('Create a pulsing star', [summary], signal)).toEqual({ name: 'create_shape',
      args: { parentId: 1, kind: 'star', rect: [80, 80, 120, 120] } });
    await expect(planner.next('Make something impossible', [], signal)).rejects.toThrow('unsupportedPrompt');
  });

  it('requires a created shape and a valid document before finishing a static draft', async () => {
    const shape = answered({ name: 'create_shape', args: {} }, []);
    await expect(planner.next('Draw a box', [summary, shape], signal)).rejects.toThrow('mockResultMalformed');
    const createdShape = answered({ name: 'create_shape', args: {} }, [2]);
    expect(await planner.next('Draw a box', [summary, createdShape], signal)).toEqual({ name: 'validate', args: {} });
    const failed = { name: 'validate', args: {}, result: { kind: 'json', value: { valid: false } } };
    await expect(planner.next('Draw a box', [summary, createdShape, failed], signal))
      .rejects.toThrow('mockValidationFailed');
    const valid = { ...failed, result: { kind: 'json', value: { valid: true } } };
    expect(await planner.next('Draw a box', [summary, createdShape, valid], signal)).toBeNull();
  });

  it.each([['blank', () => blankFrame], ['nonblank', () => staticFrame]])(
    'rejects a text preview that matches its %s baseline', async (_kind, sample) => {
    const base64 = sample();
    expect(validPng(base64)).toBe(true);
    const history: Exchange[] = [
      { name: 'get_document_summary', args: {}, result: { kind: 'json', value: {
        artboards: [{ id: 9, width: 400, height: 400 }], fonts: [{ id: 42, name: 'Roboto Regular' }],
      } } },
      { name: 'render_frame', args: {}, result: { kind: 'png', base64 } },
    ];
    const prompt = 'Create a text banner "Xin chào"';
    expect(await planner.next(prompt, history, signal)).toEqual({ name: 'apply_commands', args: { commands: [
      { op: 'addText', parentId: 9, rect: [24, 90, 270, 100], text: 'Xin chào', fontId: 42, fontSize: 28 },
    ] } });
    history.push(answered({ name: 'apply_commands', args: {} }, [43]),
      { name: 'render_frame', args: {}, result: { kind: 'png', base64 } });
    await expect(planner.next(prompt, history, signal)).rejects.toThrow('mockImageInvalid');
  });
});
