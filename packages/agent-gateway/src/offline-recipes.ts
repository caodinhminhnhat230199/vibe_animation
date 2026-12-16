import { readFileSync } from 'node:fs';
import type { ToolCall } from './planner.js';
import { validAnimatedStrip, validVisibleFrame } from './png.js';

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

function* verify(animation?: number): Recipe {
  const size = { width: 128, height: 128 };
  const image = fields(animation === undefined
    ? yield { name: 'render_frame', args: size }
    : yield { name: 'render_strip', args: { ...size, animation, from: 0, to: 1, count: 3 } });
  const visible = animation === undefined ? validVisibleFrame : validAnimatedStrip;
  if (image.kind !== 'png' || !visible(image.base64)) throw new Error('mockImageInvalid');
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

function artboard(doc: Fields): number { return id(fields(list(doc.artboards)[0]).id); }

let fontBase64: string | undefined;
function* textBanner(text: string): Recipe {
  const doc = yield* summary();
  const parentId = artboard(doc);
  const font = list(doc.fonts ?? []).map(fields).find((item) => item.name === 'Roboto Regular');
  let fontId: number;
  if (font) fontId = id(font.id);
  else {
    fontBase64 ??= readFileSync(new URL('../../../editor/src/assets/Roboto-Regular.ttf', import.meta.url), 'base64');
    fontId = id(created(yield apply({ op: 'addFont', name: 'Roboto Regular', bytes: fontBase64 }), 1)[0]);
  }
  created(yield apply({ op: 'addText', parentId, rect: [24, 90, 270, 100], text, fontId, fontSize: 28 }), 1);
  yield* verify();
}

function* button(): Recipe {
  const doc = yield* summary();
  const parentId = artboard(doc);
  const names = new Set(list(doc.stateMachines ?? []).map((item) => fields(item).name));
  let name = 'Button';
  for (let index = 2; names.has(name); index++) name = `Button ${index}`;
  const [targetId] = created(yield {
    name: 'create_shape', args: { parentId, kind: 'rect', rect: [64, 88, 192, 64] },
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

function rigShape(parentId: number, kind: 'rect' | 'ellipse', rect: number[]): Fields {
  return { op: 'addShape', parentId, kind, rect };
}

function* pendulum(ik: boolean): Recipe {
  const parentId = artboard(yield* summary());
  const [root, animation] = created(yield apply(
    { op: 'addBone', parentId, name: ik ? 'Upper arm' : 'Pendulum', x: 126, y: 82, boneLength: 64,
      rotation: ik ? 0 : Math.PI / 2 },
    { op: 'addAnimation', name: ik ? 'IK Swing' : 'Pendulum', duration: 1, loop: 'loop' },
  ), 2);
  let animatedId = id(root);
  let key = 'rotation';
  let values = [2.54, 0.6, 2.54];
  if (ik) {
    const [lower, target] = created(yield apply(
      { op: 'addBone', parentId: animatedId, name: 'Lower arm', x: 64, y: 0, boneLength: 64 },
      rigShape(parentId, 'ellipse', [150, 160, 16, 16]),
      rigShape(animatedId, 'rect', [0, -3, 64, 6]),
    ), 3);
    created(yield apply(
      { op: 'addConstraint', parentId: lower, targetId: target, kind: { type: 'ik', chainCount: 2 } },
      rigShape(id(lower), 'rect', [0, -3, 64, 6]),
    ), 2);
    animatedId = id(target);
    key = 'x';
    values = [158, 212, 158];
  } else {
    created(yield apply(
      rigShape(animatedId, 'rect', [0, -3, 64, 6]),
      rigShape(animatedId, 'ellipse', [52, -12, 24, 24]),
    ), 2);
  }
  const ids = created(yield { name: 'add_keyframes', args: { animationId: animation,
    keyframes: values.map((value, index) => ({ id: animatedId, key, time: index / 2, value })) } }, 3);
  created(yield { name: 'set_interpolation', args: { ids,
    interpolation: { type: 'cubic', x1: 0.42, y1: 0, x2: 0.58, y2: 1 } } }, 0);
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
  if (/\b(ik|inverse kinematics|pendulum)\b/i.test(request)) {
    return pendulum(/\b(ik|inverse kinematics)\b/i.test(request));
  }
  return undefined;
}
