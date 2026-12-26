/**
 * `apply_saved_motion`: the movements the user saved in the editor (My motions). They live in the browser, so the
 * editor sends their names with the run (`savedMotions`) and applies the one the agent picks (ADR-0019).
 */
import type { ToolDefinition } from './providers.js';

export const APPLY_SAVED_MOTION = 'apply_saved_motion';
const MAX_MOTIONS = 30;
const MAX_NAME = 40;

export interface SavedMotion { name: string; duration: number; loops: boolean }

/** The run's saved motions, first of each name; null when the editor sent something else. */
export function savedMotions(input: unknown): SavedMotion[] | null {
  if (input === undefined) return [];
  if (!Array.isArray(input) || input.length > MAX_MOTIONS) return null;
  const motions = new Map<string, SavedMotion>();
  for (const item of input as unknown[]) {
    if (typeof item !== 'object' || item === null) return null;
    const { name, duration, loops } = item as Record<string, unknown>;
    if (typeof name !== 'string' || !name.trim() || name.length > MAX_NAME || typeof duration !== 'number'
      || !Number.isFinite(duration) || duration <= 0 || typeof loops !== 'boolean') return null;
    if (!motions.has(name)) motions.set(name, { name, duration, loops });
  }
  return [...motions.values()];
}

export function savedMotionTool(motions: SavedMotion[]): ToolDefinition {
  const id = { type: 'integer', minimum: 0, maximum: 4294967295 };
  const list = motions.map(({ name, duration, loops }) => `${JSON.stringify(name)} (${Number(duration.toFixed(2))} s${loops ? ', loops' : ''})`);
  return {
    name: APPLY_SAVED_MOTION,
    description: 'Add a movement the user saved earlier to layers, in one undo step; it keys x, y, rotation, scale or opacity relative to each layer and makes the animation longer when needed.'
      + ' Use it when the user names one or asks for their own motion, and prefer it when one fits the request.'
      + ` duration defaults to the motion's own, strength 1 keeps its size, stagger delays each next layer. Saved: ${list.join(', ')}.`,
    inputSchema: {
      type: 'object', additionalProperties: false, required: ['name', 'ids', 'animationId'],
      properties: {
        name: { enum: motions.map(({ name }) => name) },
        ids: { type: 'array', items: id, minItems: 1, maxItems: 32 },
        animationId: id,
        startTime: { type: 'number', minimum: 0, maximum: 600 },
        duration: { type: 'number', exclusiveMinimum: 0, maximum: 600 },
        strength: { type: 'number', minimum: 0.1, maximum: 3 },
        stagger: { type: 'number', minimum: 0, maximum: 10 },
      },
    },
  };
}
