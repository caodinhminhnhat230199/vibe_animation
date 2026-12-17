import type { EditorCore } from '../../../editor/src/core/editor-core.js';
import { POINTER, type AnimationInfo, type Pose } from '../../../editor/src/core/types.js';
import { validChangedFrame } from '../src/png.js';

type Motion = 'bounce' | 'spin' | 'pulse' | 'slide' | 'fade';
type Geometry = 'Rect' | 'Ellipse' | 'Polygon' | 'Star';
export type Case = { id: string; prompt: string } & (
  { check: Motion | 'shape'; geometry: Geometry }
  | { check: 'text' | 'rename'; label: string }
  | { check: 'button' | 'ik' | 'pendulum' | 'loading' | 'no-selection' }
);
export interface Score {
  passed: boolean;
  phase: 'tool' | 'validation' | 'structural' | 'visual' | 'performance' | 'passed';
  drawCalls?: number;
  drawListBytes?: number;
  warnings?: number;
}
interface Baseline { expected: string | undefined; after: string; frame: Uint8Array }

const near = (a: number, b: number) => Math.abs(a - b) < 0.01;
const base64 = (bytes: Uint8Array) => Buffer.from(bytes).toString('base64');
const changed = (a: Uint8Array, b: Uint8Array) => validChangedFrame(base64(a), base64(b));

function keys(animation: AnimationInfo, id: number, key: string) {
  return animation.properties.find((track) => track.objectId === id && track.key === key)?.keyframes ?? [];
}

function values(animation: AnimationInfo, id: number, key: string): number[] {
  return keys(animation, id, key).map(({ value }) => typeof value === 'number' ? value : NaN);
}

function fades(animation: AnimationInfo, id: number, from: number, to: number): boolean {
  const points = values(animation, id, 'opacity');
  return near(points[0] ?? NaN, from) && near(points.at(-1) ?? NaN, to);
}

function motion(animation: AnimationInfo, id: number, check: Motion): boolean {
  switch (check) {
    case 'bounce': {
      const y = values(animation, id, 'y');
      const start = y[0] ?? NaN;
      return near(start, y.at(-1) ?? NaN) && y.some((height) => height < start);
    }
    case 'spin': {
      const rotation = values(animation, id, 'rotation');
      return near(Math.abs((rotation.at(-1) ?? NaN) - (rotation[0] ?? NaN)), 2 * Math.PI);
    }
    case 'pulse': {
      const x = values(animation, id, 'scaleX');
      const y = values(animation, id, 'scaleY');
      const start = x[0] ?? NaN;
      return near(start, x.at(-1) ?? NaN) && x.some((scale) => scale > start)
        && x.length === y.length && x.every((scale, i) => near(scale, y[i] ?? NaN));
    }
    case 'slide': {
      const x = keys(animation, id, 'x');
      return Number(x[0]?.value) < Number(x.at(-1)?.value) && x[0]?.interpolation.type === 'cubic';
    }
    case 'fade': return fades(animation, id, 0, 1);
  }
}

function buttonFailure(core: EditorCore, target: number): 'structural' | 'visual' | undefined {
  const [machine] = core.stateMachines();
  const bounds = core.bounds([target])?.aabb;
  if (!machine || !bounds) return 'structural';
  const [left, top, width, height] = bounds;
  const x = left + width / 2;
  const y = top + height / 2;
  core.playStart(machine.id);
  try {
    core.playAdvance(0.05);
    const idle = state();
    core.drawList();
    if (!core.playPointer(POINTER.down, x, y)) return 'structural';
    core.playAdvance(0.05);
    const pressed = state();
    core.drawList();
    if (!core.playPointer(POINTER.up, x, y)) return 'structural';
    core.playAdvance(0.05);
    if (!idle || !pressed || idle.id === pressed.id || state()?.id !== idle.id) return 'structural';
    const idleFrame = frame(idle.animationId);
    const pressedFrame = frame(pressed.animationId);
    if (!changed(idleFrame, pressedFrame)) return 'visual';
    return undefined;
  } finally {
    core.playStop();
  }

  function state() {
    const [id] = core.playCurrentStates();
    return machine?.layers[0]?.states.find((item) => item.id === id);
  }

  function frame(animation: number | undefined) {
    return core.renderFrame(128, 128, animation === undefined ? null : { animation, time: 0.05 });
  }
}

function rigMatches(core: EditorCore, animation: AnimationInfo, kind: 'ik' | 'pendulum'): boolean {
  const pose = { animation: animation.id, time: animation.duration / 2 };
  const { bones, constraints } = core.rig(pose);
  if (kind === 'pendulum') {
    const start = core.rig({ ...pose, time: 0 }).bones[0];
    const end = core.rig({ ...pose, time: animation.duration }).bones[0];
    const [bone] = bones;
    return bones.length === 1 && constraints.length === 0 && animation.loop === 'loop'
      && !!start && !!end && !!bone && near(start.rotation, end.rotation) && !near(start.rotation, bone.rotation);
  }
  return bones.length === 2 && constraints.some((constraint) => {
    if (constraint.type !== 'ik' || constraint.chainCount !== 2) return false;
    const tip = bones.find(({ id }) => id === constraint.parentId)?.tip;
    return !!tip && Math.hypot(tip[0] - constraint.targetPos[0], tip[1] - constraint.targetPos[1]) < 0.1;
  });
}

function loadingMatches(core: EditorCore, animation: AnimationInfo, shapes: number[]): boolean {
  const circle = shapes.find((id) => core.shape(id).geometry.some(({ type }) => type === 'Ellipse'));
  const checkmark = shapes.find((id) => core.path(id).paths.some(({ closed, vertices }) => {
    const [start, joint, end] = vertices;
    return !closed && vertices.length === 3 && !!start && !!joint && !!end
      && start.x < joint.x && joint.x < end.x && start.y < joint.y && end.y < start.y;
  }));
  return circle !== undefined && checkmark !== undefined && checkmark !== circle
    && fades(animation, circle, 1, 0) && fades(animation, checkmark, 0, 1);
}

function matches(core: EditorCore, test: Case, animations: AnimationInfo[], baseline: Baseline): boolean {
  const shapes = core.queryNodes({ typeName: 'Shape' }).map(({ id }) => id);
  const [target] = shapes;
  const [animation] = animations;
  if ('geometry' in test) {
    if (shapes.length !== 1 || target === undefined) return false;
    const geometry = core.shape(target).geometry;
    const [part] = geometry;
    if (geometry.length !== 1 || part?.type !== test.geometry) return false;
    if (test.geometry === 'Polygon' && core.props([part.id]).points?.value !== 3) return false;
    return test.check === 'shape' ? animations.length === 0 : !!animation && motion(animation, target, test.check);
  }
  switch (test.check) {
    case 'text': return core.queryNodes({ typeName: 'Text' }).some(({ id }) => {
      const { runs } = core.text(id);
      return runs.map(({ text }) => text).join('') === test.label && runs.every(({ fontId }) => fontId !== null);
    });
    case 'rename': return baseline.expected === baseline.after;
    case 'button': return target !== undefined;
    case 'ik': case 'pendulum': return !!animation && rigMatches(core, animation, test.check);
    case 'loading': return !!animation && loadingMatches(core, animation, shapes);
    case 'no-selection': return false;
  }
}

export function score(core: EditorCore, test: Case, baseline: Baseline): Score {
  const animations = core.animations();
  if (!matches(core, test, animations, baseline)) return { passed: false, phase: 'structural' };
  if (test.check === 'button') {
    const [target] = core.queryNodes({ typeName: 'Shape' });
    const phase = target ? buttonFailure(core, target.id) : 'structural';
    if (phase) return { passed: false, phase };
  }
  const animation = test.check === 'button' ? undefined : animations[0];
  const staticFrame = core.renderFrame(128, 128, null);
  let visible = changed(staticFrame, baseline.frame);
  let pose: Pose | null = null;
  if (animation) {
    const start = core.renderFrame(128, 128, { animation: animation.id, time: 0 });
    visible = [0.25, 0.5, 0.75].some((fraction) => {
      const sample = { animation: animation.id, time: animation.duration * fraction };
      const frame = core.renderFrame(128, 128, sample);
      if (!changed(start, frame)) return false;
      pose = changed(frame, baseline.frame) ? sample : { animation: animation.id, time: 0 };
      return true;
    });
    if (test.check === 'slide') visible &&= !changed(start, baseline.frame);
    if (test.check === 'loading') {
      const end = core.renderFrame(128, 128, { animation: animation.id, time: animation.duration });
      visible &&= changed(start, baseline.frame) && changed(end, baseline.frame) && changed(start, end);
    }
  } else if (test.check === 'rename') {
    visible = Buffer.from(staticFrame).equals(Buffer.from(baseline.frame));
  }
  if (!visible) return { passed: false, phase: 'visual' };
  const { drawCalls, drawListBytes, warnings } = core.perfReport(pose);
  const passed = drawCalls > 0 && drawListBytes > 0 && warnings.length === 0;
  return { passed, phase: passed ? 'passed' : 'performance', drawCalls, drawListBytes, warnings: warnings.length };
}
