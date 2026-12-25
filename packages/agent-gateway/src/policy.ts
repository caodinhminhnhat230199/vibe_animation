/** Checks on a live model's proposal before the browser runs it. */
import { CORE_TOOL_DEFINITIONS } from './core-tools.generated.js';
import { expansionAllowed } from './deepseek.js';

// Agent render proposals are capped at 1M pixels: RGBA PNG + base64 fits under 8 MiB.
const MAX_IMAGE_PIXELS = 1024 * 1024;
const MAX_SIDE = 8192;
const MAX_FRAMES = 16;
const TOOLS = new Set<string>(CORE_TOOL_DEFINITIONS.map((tool) => tool.name));

function frameCount(name: string, args: Record<string, unknown>): unknown {
  if (name === 'render_strip') return args.count;
  if (name === 'render_state_machine') return Array.isArray(args.steps) ? args.steps.length : 0;
  if (name === 'verify_motion') return Array.isArray(args.times) ? args.times.length : Array.isArray(args.steps) ? args.steps.length : 0;
  return 1;
}

const positive = (value: unknown): value is number => Number.isInteger(value) && (value as number) >= 1;

export function imageAllowed(name: string, args: Record<string, unknown>): boolean {
  if (name !== 'render_frame' && name !== 'render_strip' && name !== 'render_state_machine' && name !== 'verify_motion') return true;
  const { width, height } = args;
  const count = frameCount(name, args);
  if (!positive(width) || !positive(height) || !positive(count) || count > MAX_FRAMES) return false;
  const totalWidth = width * count + count - 1;
  return totalWidth <= MAX_SIDE && height <= MAX_SIDE && totalWidth * height <= MAX_IMAGE_PIXELS;
}

/** Says what is wrong with a refused render, with the largest size of the same shape that fits. */
function imageBudgetMessage(name: string, args: Record<string, unknown>): string {
  const { width, height } = args;
  const count = frameCount(name, args);
  if (!positive(width) || !positive(height) || !positive(count) || count > MAX_FRAMES) {
    return `Renders need a whole-number width and height of at least 1, and 1 to ${MAX_FRAMES} frames.`;
  }
  const total = width * count + count - 1;
  const scale = Math.min(Math.sqrt(MAX_IMAGE_PIXELS / (total * height)), MAX_SIDE / total, MAX_SIDE / height);
  const fitWidth = Math.max(1, Math.floor((total * scale - count + 1) / count));
  const fitHeight = Math.max(1, Math.floor(height * scale));
  return `The image would be ${total}x${height}, over the budget of ${MAX_IMAGE_PIXELS} pixels for all frames together `
    + `(${MAX_SIDE} per side). For ${count} frame(s) use at most width ${fitWidth}, height ${fitHeight}, or fewer frames.`;
}

/** Why a live model's proposal is refused; the model gets the message and may try again. */
export function deepseekPolicyError(allowed: ReadonlySet<string>, proposal: { name: string; args: Record<string, unknown> }):
  { code: 'toolDenied' | 'imageBudget'; message: string } | null {
  if (!TOOLS.has(proposal.name) || !allowed.has(proposal.name)) {
    return {
      code: 'toolDenied',
      message: `Tool "${proposal.name}" is not available. Use only declared tools: ${[...allowed].join(', ')}.`,
    };
  }
  if (proposal.name === 'apply_commands' && !expansionAllowed(proposal.args.commands)) {
    return {
      code: 'toolDenied',
      message: 'The duplicate command is disallowed. Create shapes or layers explicitly with create or addShape instead.',
    };
  }
  if (!imageAllowed(proposal.name, proposal.args)) {
    return {
      code: 'imageBudget',
      message: imageBudgetMessage(proposal.name, proposal.args),
    };
  }
  return null;
}
