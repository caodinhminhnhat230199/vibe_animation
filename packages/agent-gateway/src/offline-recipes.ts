import { readFileSync } from 'node:fs';
import type { ToolCall } from './planner.js';
import { validAnimatedStrip, validChangedFrame } from './png.js';

type Recipe = Generator<ToolCall, void, unknown>;
type Fields = Record<string, unknown>;

function fields(value: unknown): Fields {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) throw new Error('mockResultMalformed');
  return value as Fields;
}

function list(value: unknown): unknown[] {
  if (!Array.isArray(value)) throw new Error('mockResultMalformed');
  return value;
}

function id(value: unknown): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 0 || value > 0xffffffff) {
    throw new Error('mockResultMalformed');
  }
  return value;
}

function json(result: unknown): unknown {
  const response = fields(result);
  if (response.kind !== 'json') throw new Error('mockResultMalformed');
  return response.value;
}

function created(result: unknown, count: number): number[] {
  const ids = list(fields(json(result)).created).map(id);
  if (ids.length !== count) throw new Error('mockResultMalformed');
  return ids;
}

function apply(...commands: Fields[]): ToolCall { return { name: 'apply_commands', args: { commands } }; }
const FRAME_SIZE = { width: 128, height: 128 };

function* verify(animation?: number, baseline?: Fields): Recipe {
  const image = fields(animation === undefined
    ? yield { name: 'render_frame', args: FRAME_SIZE }
    : yield { name: 'render_strip', args: { ...FRAME_SIZE, animation, from: 0, to: 1, count: 3 } });
  const visible = animation === undefined
    ? baseline?.kind === 'png' && validChangedFrame(image.base64, baseline.base64)
    : validAnimatedStrip(image.base64);
  if (image.kind !== 'png' || !visible) throw new Error('mockImageInvalid');
  yield* validate();
  const metrics = fields(json(yield { name: 'perf_report', args: animation === undefined ? {} : { animation, time: 0.5 } }));
  if (typeof metrics.drawListBytes !== 'number' || !Number.isInteger(metrics.drawListBytes) || metrics.drawListBytes <= 0
    || typeof metrics.drawCalls !== 'number' || !Number.isInteger(metrics.drawCalls) || metrics.drawCalls <= 0) {
    throw new Error('mockPerfInvalid');
  }
}

function* validate(): Recipe {
  if (fields(json(yield { name: 'validate', args: {} })).valid !== true) throw new Error('mockValidationFailed');
}

function* summary(): Generator<ToolCall, Fields, unknown> {
  return fields(json(yield { name: 'get_document_summary', args: {} }));
}

function artboard(doc: Fields): { parentId: number; scale: number } {
  const board = fields(list(doc.artboards)[0]);
  const { width, height } = board;
  if (typeof width !== 'number' || !Number.isFinite(width) || width <= 0
    || typeof height !== 'number' || !Number.isFinite(height) || height <= 0) {
    throw new Error('mockArtboardInvalid');
  }
  // Author all recipes in a 320 × 320 area, shrinking it to fit either side of a smaller artboard.
  return { parentId: id(board.id), scale: Math.min(1, width / 320, height / 320) };
}

export function layoutFromSummary(result: unknown) { return artboard(fields(json(result))); }

let fontBase64: string | undefined;
function* textBanner(text: string): Recipe {
  const doc = yield* summary();
  const { parentId, scale } = artboard(doc);
  const before = fields(yield { name: 'render_frame', args: FRAME_SIZE });
  const font = list(doc.fonts ?? []).map(fields).find((item) => item.name === 'Roboto Regular');
  let fontId: number;
  if (font) fontId = id(font.id);
  else {
    fontBase64 ??= readFileSync(new URL('../../../editor/src/assets/Roboto-Regular.ttf', import.meta.url), 'base64');
    fontId = id(created(yield apply({ op: 'addFont', name: 'Roboto Regular', bytes: fontBase64 }), 1)[0]);
  }
  const fontSize = Math.min(28, 270 / Array.from(text).length) * scale;
  created(yield apply({ op: 'addText', parentId, rect: [24, 90, 270, 100].map((value) => value * scale),
    text, fontId, fontSize }), 1);
  yield* verify(undefined, before);
}

function* button(): Recipe {
  const doc = yield* summary();
  const { parentId, scale } = artboard(doc);
  const names = new Set(list(doc.stateMachines ?? []).map((item) => fields(item).name));
  let name = 'Button';
  for (let index = 2; names.has(name); index++) name = `Button ${index}`;
  const [targetId] = created(yield {
    name: 'create_shape', args: { parentId, kind: 'rect', rect: [64, 88, 192, 64].map((value) => value * scale) },
  }, 1);
  const [idle, pressed, stateMachineId] = created(yield apply(
    { op: 'addAnimation', name: 'Idle', duration: 1 },
    { op: 'addAnimation', name: 'Pressed', duration: 1 },
    { op: 'addStateMachine', name },
  ), 3);
  const machines = list(json(yield { name: 'get_state_machines', args: {} })).map(fields);
  const machine = fields(machines.find((item) => item.id === stateMachineId));
  const layer = fields(list(machine.layers)[0]);
  const layerId = id(layer.id);
  const entry = fields(list(layer.states).map(fields).find((state) => state.kind === 'entry'));
  const [inputId, idleState, pressedState] = created(yield apply(
    { op: 'addInput', stateMachineId, kind: 'bool', name: 'pressed' },
    { op: 'addState', layerId, kind: 'animation', animationId: idle, x: 190, y: 40 },
    { op: 'addState', layerId, kind: 'animation', animationId: pressed, x: 380, y: 40 },
    { op: 'setKeyframe', animationId: pressed, id: targetId, key: 'opacity', time: 0, value: 0.9 },
    { op: 'setKeyframe', animationId: pressed, id: targetId, key: 'opacity', time: 1, value: 0.55 },
  ), 5);
  const [, press, release] = created(yield apply(
    { op: 'addTransition', fromId: id(entry.id), toId: idleState, duration: 0 },
    { op: 'addTransition', fromId: idleState, toId: pressedState, duration: 0 },
    { op: 'addTransition', fromId: pressedState, toId: idleState, duration: 0 },
  ), 3);
  created(yield apply(
    { op: 'addCondition', transitionId: press, inputId },
    { op: 'addCondition', transitionId: release, inputId, operator: 'notEqual' },
    ...['down', 'up', 'exit'].map((pointerEvent) => ({ op: 'addListener', stateMachineId, targetId,
      pointerEvent, actions: [{ type: 'setBool', inputId, change: pointerEvent === 'down' ? 'setTrue' : 'setFalse' }] })),
  ), 5);
  yield* verify(id(pressed));
}

function* pendulum(ik: boolean): Recipe {
  const { parentId, scale } = artboard(yield* summary());
  const shape = (parentId: number, kind: 'rect' | 'ellipse', rect: number[]): Fields =>
    ({ op: 'addShape', parentId, kind, rect: rect.map((value) => value * scale) });
  const [root, animation] = created(yield apply(
    { op: 'addBone', parentId, name: ik ? 'Upper arm' : 'Pendulum', x: 126 * scale, y: 82 * scale, boneLength: 64 * scale,
      rotation: ik ? 0 : Math.PI / 2 },
    { op: 'addAnimation', name: ik ? 'IK Swing' : 'Pendulum', duration: 1, loop: 'loop' },
  ), 2);
  let animatedId = id(root);
  let key = 'rotation';
  let values = [2.54, 0.6, 2.54];
  if (ik) {
    const [lower, target] = created(yield apply(
      { op: 'addBone', parentId: animatedId, name: 'Lower arm', x: 64 * scale, y: 0, boneLength: 64 * scale },
      shape(parentId, 'ellipse', [150, 160, 16, 16]),
      shape(animatedId, 'rect', [0, -3, 64, 6]),
    ), 3);
    created(yield apply(
      { op: 'addConstraint', parentId: lower, targetId: target, kind: { type: 'ik', chainCount: 2 } },
      shape(id(lower), 'rect', [0, -3, 64, 6]),
    ), 2);
    animatedId = id(target);
    key = 'x';
    values = [158, 212, 158].map((value) => value * scale);
  } else {
    created(yield apply(
      shape(animatedId, 'rect', [0, -3, 64, 6]),
      shape(animatedId, 'ellipse', [52, -12, 24, 24]),
    ), 2);
  }
  const ids = created(yield { name: 'add_keyframes', args: { animationId: animation,
    keyframes: values.map((value, index) => ({ id: animatedId, key, time: index / 2, value })) } }, 3);
  created(yield { name: 'set_interpolation', args: { ids,
    interpolation: { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } } }, 0);
  yield* verify(id(animation));
}

function* loadingSuccess(): Recipe {
  const { parentId, scale } = artboard(yield* summary());
  const [circle, checkmark, animation] = created(yield apply(
    { op: 'addShape', parentId, kind: 'ellipse', rect: [84, 84, 152, 152].map((value) => value * scale) },
    { op: 'addPath', parentId, closed: false,
      vertices: [{ x: 104, y: 162 }, { x: 144, y: 202 }, { x: 218, y: 116 }]
        .map(({ x, y }) => ({ x: x * scale, y: y * scale })) },
    { op: 'addAnimation', name: 'Loading to Success', duration: 1, loop: 'oneShot' },
  ), 3);
  const keyframes = [
    { id: circle, time: 0, value: 1 },
    { id: circle, time: 1, value: 0 },
    { id: checkmark, time: 0, value: 0 },
    { id: checkmark, time: 0.25, value: 0 },
    { id: checkmark, time: 1, value: 1 },
  ].map((point) => ({ ...point, key: 'opacity' }));
  created(yield { name: 'add_keyframes', args: { animationId: animation, keyframes } }, keyframes.length);
  yield* verify(id(animation));
}

function* rename(name: string): Recipe {
  const ids = list(fields(json(yield { name: 'get_selection', args: {} })).ids);
  if (ids.length !== 1) throw new Error('mockSelectOneLayer');
  created(yield { name: 'set_property', args: { id: id(ids[0]), key: 'name', value: name } }, 0);
  yield* validate();
}

export function offlineRecipe(prompt: string): Recipe | undefined {
  const quotes = /"([^"\n]+)"|“([^”\n]+)”/u;
  const quoted = quotes.exec(prompt);
  const label = (quoted?.[1] ?? quoted?.[2])?.trim();
  const request = prompt.replace(quotes, '');
  if (/\brename\b/i.test(request)) {
    if (!label || label.length > 120) throw new Error('unsupportedPrompt');
    return rename(label);
  }
  if (/\b(text|banner)\b|văn bản/i.test(request)) {
    if (label && label.length > 120) throw new Error('unsupportedPrompt');
    return textBanner(label || 'Xin chào Việt Nam');
  }
  if (/\b(button|state machine)\b/i.test(request) && /\b(state machine|interactive|click|press)\b/i.test(request)) {
    return button();
  }
  if (/\bloading\b/i.test(request) && /\b(success|checkmark)\b/i.test(request)) return loadingSuccess();
  if (/\b(ik|inverse kinematics|pendulum)\b/i.test(request)) {
    return pendulum(/\b(ik|inverse kinematics)\b/i.test(request));
  }
  return undefined;
}
