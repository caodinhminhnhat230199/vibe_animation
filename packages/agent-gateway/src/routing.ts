import type { DeepSeekReasoningEffort } from './deepseek.js';

export interface RoutingContext {
  baseEffort: DeepSeekReasoningEffort;
  processedSteps: number;
  remainingSteps?: number;
  lastTool?: string;
  validatedSinceEdit: boolean;
}

const VISUAL_REVIEW_TOOLS = new Set(['render_frame', 'render_strip', 'render_state_machine']);
const TRIVIAL_TOOLS = new Set(['validate', 'perf_report', 'get_selection']);

/**
 * Adaptive reasoning effort selector:
 * - Preserves full configured effort on initial planning (step 0) and visual critique turns.
 * - Steps down high/max effort to `low` during final wrap-up or trivial validation turns to cut latency & cost.
 */
export function selectReasoningEffort(ctx: RoutingContext): DeepSeekReasoningEffort {
  const { baseEffort, processedSteps, remainingSteps, lastTool, validatedSinceEdit } = ctx;
  if (baseEffort === 'none' || baseEffort === 'low') return baseEffort;
  if (processedSteps === 0) return baseEffort;
  if (lastTool && VISUAL_REVIEW_TOOLS.has(lastTool)) return baseEffort;
  if (remainingSteps !== undefined && remainingSteps <= 2) return 'low';
  if (validatedSinceEdit || (lastTool && TRIVIAL_TOOLS.has(lastTool))) return 'low';
  return baseEffort;
}

/** Prompts at least this long, or any attached reference, count as a hard brief. */
export const HARD_BRIEF_CHARS = 2000;

/**
 * Hard briefs (references attached or a long prompt) get at least `low` effort: at `none` the 8,192-token output
 * cap overflows on the large apply_commands batches they need.
 */
export function minimumEffort(
  effort: DeepSeekReasoningEffort | undefined,
  brief: { prompt: string; references: number },
): DeepSeekReasoningEffort | undefined {
  const hard = brief.references > 0 || brief.prompt.length >= HARD_BRIEF_CHARS;
  return hard && (effort === undefined || effort === 'none') ? 'low' : effort;
}
