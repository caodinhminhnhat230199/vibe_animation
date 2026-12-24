import type { ToolCall } from './planner.js';
import type { ToolDefinition } from './providers.js';

const PLAN = 'plan_draft';
const REVIEW = 'review_draft';
const MAX_CHECKS = 12;
const MAX_LABEL = 160;
const MAX_SECTION = 240;
const STATUSES = ['met', 'unmet', 'unverified'] as const;
type ReviewStatus = typeof STATUSES[number];

export interface DraftChecklist {
  parts: string;
  timeline: string;
  states: string;
  checks: Array<{ label: string; status: 'pending' | ReviewStatus }>;
}

const sections = { type: 'string', minLength: 1, maxLength: MAX_SECTION };
const planTool: ToolDefinition = {
  name: PLAN, description: 'Record the parts, timeline, states, and prompt-derived acceptance checks before editing.',
  inputSchema: {
    type: 'object', additionalProperties: false, required: ['parts', 'timeline', 'states', 'checks'],
    properties: {
      parts: sections, timeline: sections, states: sections,
      checks: { type: 'array', minItems: 1, maxItems: MAX_CHECKS,
        items: { type: 'string', minLength: 1, maxLength: MAX_LABEL } },
    },
  },
};
const reviewTool: ToolDefinition = {
  name: REVIEW, description: 'After validating, mark each original check in order using observed draft evidence.',
  inputSchema: {
    type: 'object', additionalProperties: false, required: ['results'],
    properties: { results: { type: 'array', minItems: 1, maxItems: MAX_CHECKS,
      items: { type: 'string', enum: STATUSES } } },
  },
};

/** Tools that leave the document as it is. */
export const READ_TOOLS: ReadonlySet<string> = new Set([
  'get_document_summary', 'get_selection', 'query_nodes', 'get_animation', 'get_state_machines',
  'get_rig', 'render_frame', 'render_strip', 'render_state_machine', 'verify_motion', 'validate', 'perf_report',
  'ask_user', 'quality_report', 'measure_text', 'get_visual_bounds', 'analyze_reference',
]);
const text = (value: unknown, limit: number): value is string =>
  typeof value === 'string' && value.length <= limit && value.trim().length > 0;
const status = (value: unknown): value is ReviewStatus =>
  value === 'met' || value === 'unmet' || value === 'unverified';

export class DraftPlanning {
  private checklist?: DraftChecklist;
  private reviewed = false;
  private openMotionWarnings = 0;
  private sawMotionWarnings = false;
  private failingQuality: string[] = [];
  private sawQualityFailure = false;

  constructor(private readonly emit: (checklist: DraftChecklist) => void) {}

  private snapshot(): DraftChecklist | undefined {
    if (!this.checklist) return undefined;
    const checks = [...this.checklist.checks];
    if (this.openMotionWarnings > 0) {
      checks.push({ label: `Fix validate motion warnings (${this.openMotionWarnings} open)`, status: 'unmet' });
    } else if (this.sawMotionWarnings) {
      checks.push({ label: 'Fix validate motion warnings', status: 'met' });
    }
    if (this.failingQuality.length > 0) {
      checks.push({ label: `Fix quality_report metrics (${this.failingQuality.join(', ')})`, status: 'unmet' });
    } else if (this.sawQualityFailure) {
      checks.push({ label: 'Fix quality_report metrics', status: 'met' });
    }
    return { ...this.checklist, checks };
  }

  recordToolResult(name: string, result: unknown): void {
    if (typeof result !== 'object' || result === null || (result as Record<string, unknown>).kind !== 'json') return;
    const value = (result as { value?: unknown }).value;
    if (typeof value !== 'object' || value === null || 'error' in value) return;
    if (name === 'quality_report') {
      const report = value as Record<string, unknown>;
      const failing = ['jointGaps', 'aliasing', 'stillness', 'fidelity'].filter((metric) => {
        const entry = report[metric];
        return typeof entry === 'object' && entry !== null && (entry as { passed?: unknown }).passed === false;
      });
      if (failing.length === 0 && report.passed === false) failing.push('overall');
      const prev = this.failingQuality.join(',');
      this.failingQuality = failing;
      if (failing.length > 0) this.sawQualityFailure = true;
      if (prev !== failing.join(',') && this.checklist) this.emit(this.snapshot()!);
      return;
    }
    if (name !== 'validate') return;
    const motion = (value as { motion?: unknown }).motion;
    if (typeof motion !== 'object' || motion === null) return;
    const record = motion as { totalWarnings?: unknown; warnings?: unknown };
    const count = typeof record.totalWarnings === 'number' && Number.isFinite(record.totalWarnings) && record.totalWarnings >= 0
      ? Math.floor(record.totalWarnings)
      : (Array.isArray(record.warnings) ? record.warnings.length : undefined);
    if (count === undefined) return;
    const prev = this.openMotionWarnings;
    this.openMotionWarnings = count;
    if (count > 0) this.sawMotionWarnings = true;
    if (prev !== count && this.checklist) this.emit(this.snapshot()!);
  }

  tools(): ToolDefinition[] {
    if (this.reviewed) return [];
    return [this.checklist ? reviewTool : planTool];
  }

  instruction(): string {
    if (this.reviewed) return ' The checklist is reviewed. Finish the draft.';
    return this.checklist
      ? ' After edits, passing quality_report, and successful validation (with zero motion warnings), call review_draft before finishing. Check each original item against evidence; use unverified when you lack evidence.'
      : ' Before making any edits, call plan_draft with parts and pivots, timeline, states (or static), and a checklist derived from the prompt.';
  }

  process(call: ToolCall, validated: boolean): string | true | undefined {
    const { name, args } = call;
    if (name === PLAN) {
      if (this.checklist) return 'A draft plan has already been recorded.';
      const { parts, timeline, states, checks } = args;
      if (!text(parts, MAX_SECTION) || !text(timeline, MAX_SECTION) || !text(states, MAX_SECTION)
        || !Array.isArray(checks) || checks.length < 1 || checks.length > MAX_CHECKS
        || !checks.every((label: unknown) => text(label, MAX_LABEL))) return 'Supply a bounded plan and at least one check.';
      this.checklist = { parts, timeline, states, checks: checks.map((label: string) => ({ label, status: 'pending' })) };
    } else if (name === REVIEW) {
      if (!this.checklist || this.reviewed || !validated) return 'Record one review after a successful validate call.';
      if (this.openMotionWarnings > 0) {
        return `Fix all motion warnings reported by validate (${this.openMotionWarnings} open) before calling review_draft.`;
      }
      if (this.failingQuality.length > 0) {
        return `Fix failing quality_report metrics (${this.failingQuality.join(', ')}) before calling review_draft.`;
      }
      const { results } = args;
      if (!Array.isArray(results) || results.length !== this.checklist.checks.length || !results.every(status)) {
        return 'Supply one review status per check, in the original order.';
      }
      this.checklist = { ...this.checklist, checks: this.checklist.checks.map(({ label }, i) => ({
        label, status: results[i] ?? 'unverified',
      })) };
      this.reviewed = true;
    } else {
      if (READ_TOOLS.has(name)) return undefined;
      if (!this.checklist) return 'Call plan_draft before editing.';
      if (this.reviewed) return 'The review is complete. Finish without further edits.';
      return undefined;
    }
    this.emit(this.snapshot()!);
    return true;
  }

  hasPlan(): boolean { return this.checklist !== undefined; }
  hasOpenIssues(): boolean { return this.openMotionWarnings > 0 || this.failingQuality.length > 0; }
  complete(): boolean { return this.reviewed; }
}
