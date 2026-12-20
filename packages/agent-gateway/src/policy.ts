/** Checks on a live model's proposal before the browser runs it. */
import { CORE_TOOL_DEFINITIONS } from './core-tools.generated.js';
import { expansionAllowed } from './deepseek.js';

// Agent render proposals are capped at 1M pixels: RGBA PNG + base64 fits under 8 MiB.
const MAX_IMAGE_PIXELS = 1024 * 1024;
const TOOLS = new Set<string>(CORE_TOOL_DEFINITIONS.map((tool) => tool.name));

export function imageAllowed(name: string, args: Record<string, unknown>): boolean {
  if (name !== 'render_frame' && name !== 'render_strip' && name !== 'render_state_machine' && name !== 'verify_motion') return true;
  const { width, height } = args;
  const count = name === 'render_strip'
    ? args.count
    : name === 'render_state_machine'
      ? (Array.isArray(args.steps) ? args.steps.length : 0)
      : name === 'verify_motion'
        ? (Array.isArray(args.times) ? args.times.length : Array.isArray(args.steps) ? args.steps.length : 0)
        : 1;
  if (!Number.isInteger(width) || !Number.isInteger(height) || !Number.isInteger(count)
    || (width as number) < 1 || (height as number) < 1 || (count as number) < 1
    || (count as number) > 16) return false;
  const totalWidth = (width as number) * (count as number) + (count as number) - 1;
  return totalWidth <= 8192 && (height as number) <= 8192 &&
    totalWidth * (height as number) <= MAX_IMAGE_PIXELS;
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
      message: 'Render dimensions exceed the 1M pixel budget or count > 16. Use smaller width/height or fewer frames.',
    };
  }
  return null;
}
