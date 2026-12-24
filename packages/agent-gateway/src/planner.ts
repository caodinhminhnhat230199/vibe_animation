import { validAnimatedStrip } from './png.js';
import { layoutFromSummary, offlineRecipe } from './offline-recipes.js';

/** Tool proposals contain arguments only. The browser owns and executes the document. */
export interface ToolCall { name: string; args: Record<string, unknown> }
export interface Exchange extends ToolCall { result: unknown }
export interface Planner {
  describe(prompt: string): string;
  next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null>;
  /** The model's closing words when it answered without a plan or an edit. */
  reply?(): string | undefined;
  /** Releases what the planner holds (a CLI process) once the run ends. */
  close?(): void;
}

type Shape = 'rect' | 'ellipse' | 'polygon' | 'star';
type Motion = 'bounce' | 'spin' | 'pulse' | 'slide' | 'fade';

function intent(prompt: string): { shape: Shape; motion?: Motion } | null {
  const motion: Motion | undefined = /\bbounc/i.test(prompt) ? 'bounce'
    : /\b(spin|rotat)/i.test(prompt) ? 'spin'
      : /\bpuls/i.test(prompt) ? 'pulse'
        : /\bslid/i.test(prompt) ? 'slide'
          : /\bfad/i.test(prompt) ? 'fade' : undefined;
  const shape: Shape | undefined = /\b(stars?|sparkles?)\b/i.test(prompt) ? 'star'
    : /\b(ball|circle|ellipse|spinner)/i.test(prompt) ? 'ellipse'
      : /\bpolygon/i.test(prompt) ? 'polygon'
        : /\b(box|rectangle|rect|card|button)/i.test(prompt) ? 'rect' : undefined;
  if (!shape && !motion) return null;
  return { shape: shape ?? (motion === 'bounce' || motion === 'spin' ? 'ellipse' : 'rect'), motion };
}

function created(history: readonly Exchange[], index: number): number[] {
  const result = history[index]?.result;
  if (typeof result !== 'object' || result === null || !('kind' in result) || result.kind !== 'json'
    || !('value' in result) || typeof result.value !== 'object' || result.value === null
    || !('created' in result.value) || !Array.isArray(result.value.created)
    || !result.value.created.every((id: unknown) => Number.isInteger(id) && (id as number) >= 0
      && (id as number) <= 0xffffffff)) {
    throw new Error('mockResultMalformed');
  }
  return result.value.created as number[];
}

function firstCreated(history: readonly Exchange[], index: number): number {
  const id = created(history, index)[0];
  if (id === undefined) throw new Error('mockResultMalformed');
  return id;
}

function validated(history: readonly Exchange[], index: number): void {
  const result = history[index]?.result;
  if (typeof result !== 'object' || result === null || !('kind' in result) || result.kind !== 'json'
    || !('value' in result) || typeof result.value !== 'object' || result.value === null
    || !('valid' in result.value) || result.value.valid !== true) throw new Error('mockValidationFailed');
}

function keys(motion: Motion, shapeId: number, scale: number): Array<{ id: number; key: string; time: number; value: number }> {
  const samples: Record<Motion, Array<[string, number, number]>> = {
    bounce: [['y', 0, 80], ['y', 0.5, 20], ['y', 1, 80]],
    spin: [['rotation', 0, 0], ['rotation', 1, 6.28318]],
    pulse: [['scaleX', 0, 1], ['scaleX', 0.5, 1.3], ['scaleX', 1, 1],
      ['scaleY', 0, 1], ['scaleY', 0.5, 1.3], ['scaleY', 1, 1]],
    slide: [['x', 0, -60], ['x', 1, 180]],
    fade: [['opacity', 0, 0], ['opacity', 1, 1]],
  };
  return samples[motion].map(([key, time, value]) => ({ id: shapeId, key, time,
    value: key === 'x' || key === 'y' ? value * scale : value }));
}

/** Deterministic planner for offline authoring, CI and evaluation. */
export class BuiltInPlanner implements Planner {
  describe(prompt: string): string { return `Offline plan for: ${prompt.slice(0, 120)}`; }

  async next(prompt: string, exchanges: readonly Exchange[]): Promise<ToolCall | null> {
    const recipe = offlineRecipe(prompt);
    if (recipe) {
      let step = recipe.next();
      for (const exchange of exchanges) {
        if (step.done || step.value.name !== exchange.name) throw new Error('mockResultMalformed');
        step = recipe.next(exchange.result);
      }
      return step.done ? null : step.value;
    }
    const plan = intent(prompt);
    if (!plan) throw new Error('unsupportedPrompt');
    const [summary, ...history] = exchanges;
    if (!summary) return { name: 'get_document_summary', args: {} };
    const { parentId, scale } = layoutFromSummary(summary.result);
    if (history.length === 0) {
      return { name: 'create_shape', args: { parentId, kind: plan.shape,
        rect: [80, 80, 120, plan.motion ? 120 : 80].map((value) => value * scale) } };
    }
    if (!plan.motion) {
      if (history.length === 1) {
        firstCreated(history, 0);
        return { name: 'validate', args: {} };
      }
      validated(history, 1);
      return null;
    }
    if (history.length === 1) {
      firstCreated(history, 0);
      return { name: 'apply_commands', args: { commands: [{ op: 'addAnimation',
        name: plan.motion.charAt(0).toUpperCase() + plan.motion.slice(1), duration: 1, loop: 'loop' }] } };
    }
    const shapeId = firstCreated(history, 0);
    const animationId = firstCreated(history, 1);
    if (history.length === 2) return { name: 'add_keyframes', args: {
      animationId, keyframes: keys(plan.motion, shapeId, scale),
    } };
    if (history.length === 3) {
      const ids = created(history, 2);
      if (ids.length !== keys(plan.motion, shapeId, scale).length) throw new Error('mockResultMalformed');
      return { name: 'set_interpolation', args: {
        ids, interpolation: { type: 'cubic', x1: 0.25, y1: 0.1, x2: 0.75, y2: 0.9 },
      } };
    }
    if (history.length === 4) {
      created(history, 3);
      return { name: 'render_strip', args: {
        animation: animationId, from: 0, to: 1, count: 3, width: 128, height: 128,
      } };
    }
    if (history.length === 5) {
      const result = history[4]?.result;
      if (typeof result !== 'object' || result === null || !('kind' in result) || result.kind !== 'png'
        || !('base64' in result) || !validAnimatedStrip(result.base64)) throw new Error('mockImageInvalid');
      return { name: 'validate', args: {} };
    }
    if (history.length === 6) {
      validated(history, 5);
      return { name: 'perf_report', args: { animation: animationId, time: 0.5 } };
    }
    if (history.length === 7) {
      const result = history[6]?.result;
      if (typeof result !== 'object' || result === null || !('kind' in result) || result.kind !== 'json'
        || !('value' in result) || typeof result.value !== 'object' || result.value === null
        || !('drawListBytes' in result.value) || !Number.isInteger(result.value.drawListBytes)
        || (result.value.drawListBytes as number) <= 0
        || !('drawCalls' in result.value) || !Number.isInteger(result.value.drawCalls)
        || (result.value.drawCalls as number) <= 0) throw new Error('mockPerfInvalid');
    }
    return null;
  }
}
