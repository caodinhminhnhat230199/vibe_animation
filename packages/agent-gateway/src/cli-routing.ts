/**
 * Stage-based model routing (V4 Q15): when Quality mode is on, runs a build pass with the user's
 * selected model followed by a review-and-fix pass with the account's strongest model at high effort,
 * sharing one run ID, one MCP endpoint, and one temp working folder.
 */
import { randomBytes } from 'node:crypto';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ASK_USER, START_VARIANT } from './ask-user.js';
import type { CliProvider } from './cli-agents.js';
import { cliReferencePrompt, type CliAgent, type CliPlannerOptions } from './cli-planner.js';
import { referenceImageData } from './deepseek.js';
import { READ_TOOLS } from './draft-checklist.js';
import type { McpHandler, McpTool, McpToolResult } from './mcp.js';
import type { Exchange, Planner, ToolCall } from './planner.js';
import { previewPng, stripMotionDelta } from './png.js';
import type { AgentModel } from './setup.js';

export interface StageEvent {
  stage: 'build' | 'review';
  model: string;
  effort?: string;
}

export const STRONGEST_MODELS: Record<CliProvider, readonly string[]> = {
  claude: ['claude-opus-5-6', 'claude-opus-5-5', 'claude-opus-5', 'claude-opus-4-8', 'claude-opus-4-7', 'claude-opus-4-6', 'claude-sonnet-5-6', 'claude-sonnet-5-5'],
  codex: ['gpt-5.4', 'gpt-5.3-codex', 'gpt-5.2-codex', 'o3', 'gpt-5'],
  gemini: ['gemini-4-neon', 'gemini-3-pro', 'gemini-2.5-pro'],
};

const EFFORT_RANK = ['high', 'max', 'xhigh', 'medium', 'low'] as const;
const RENDER_TOOLS = new Set(['render_frame', 'render_strip', 'render_state_machine', 'verify_motion']);
const MAX_IMAGES = 12;
const MAX_TEXT = 65_536;
const MAX_SUMMARY = 4_000;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function mcpText(value: string, isError = false): McpToolResult {
  return { content: [{ type: 'text', text: value }], ...(isError ? { isError: true } : {}) };
}

/** Picks the strongest available model for `provider` from the account's listed models. */
export function selectStrongestModel(
  provider: CliProvider,
  models: readonly AgentModel[] | undefined,
  fallbackModel: string,
): { model: string; effort?: string } {
  const list = models ?? [];
  const preferred = STRONGEST_MODELS[provider];
  const byId = new Map(list.map((m) => [m.id, m]));
  let picked: AgentModel | undefined;
  for (const id of preferred) {
    const candidate = byId.get(id);
    if (candidate && !candidate.note && !candidate.older) {
      picked = candidate;
      break;
    }
  }
  if (!picked) {
    for (const id of preferred) {
      const candidate = byId.get(id);
      if (candidate && !candidate.note) {
        picked = candidate;
        break;
      }
    }
  }
  picked ??= list.find((m) => !m.note && !m.older) ?? list[0];
  const model = picked?.id ?? fallbackModel;
  const efforts = picked?.efforts;
  const effort = efforts?.length
    ? (EFFORT_RANK.find((e) => efforts.includes(e)) ?? efforts[0])
    : undefined;
  return { model, ...(effort ? { effort } : {}) };
}

export interface TwoPassCliPlannerOptions extends CliPlannerOptions {
  reviewModel: string;
  reviewEffort?: string;
  onStage?: (stage: StageEvent) => void;
}

interface Queued { call: ToolCall; answer: (result: McpToolResult) => void }

/** Runs a build pass and then a review-and-fix pass under one MCP token and one run ID. */
export class TwoPassCliPlanner implements Planner {
  readonly token = randomBytes(24).toString('hex');
  readonly mcp: McpHandler;
  private readonly queue: Queued[] = [];
  private dispatched?: Queued;
  private qualityReportPending = false;
  private qualityReportDispatched = false;
  private qualityReportText?: string;
  private wake?: () => void;
  private started = false;
  private finished = false;
  private abortBound = false;
  private failure?: Error;
  private images = 0;
  private dir?: string;
  private readonly controller = new AbortController();
  private buildSummary = '';
  /** A tool that may change the document ran. */
  private edited = false;
  /** The build pass made variants; a review pass would only see the last one, and could not reopen the others. */
  private variants = false;
  private readonly hasQualityTool: boolean;

  constructor(
    private readonly agent: CliAgent,
    private readonly tools: readonly McpTool[],
    private readonly options: TwoPassCliPlannerOptions,
  ) {
    this.hasQualityTool = tools.some(({ name }) => name === 'quality_report');
    const references = options.references ?? [];
    const reference: McpTool[] = references.length ? [{
      name: 'get_reference',
      description: `Show one of the ${references.length} reference images the user attached (index 0..${references.length - 1}).`,
      inputSchema: {
        type: 'object',
        properties: { index: { type: 'integer', minimum: 0, maximum: references.length - 1 } },
        required: ['index'],
      },
    }] : [];
    this.mcp = {
      tools: [...tools, ...reference],
      call: (name, args) => {
        if (name === 'get_reference') return Promise.resolve(this.reference(args.index));
        if (this.finished || this.controller.signal.aborted) return Promise.resolve(mcpText('The run has ended.', true));
        return new Promise((answer) => {
          this.queue.push({ call: { name, args }, answer });
          this.notify();
        });
      },
    };
  }

  describe(prompt: string): string {
    return `${this.agent.label} quality plan for: ${prompt.slice(0, 120)}`;
  }

  async next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null> {
    if (!this.abortBound) {
      this.abortBound = true;
      signal.addEventListener('abort', () => this.close(), { once: true });
    }
    if (this.qualityReportDispatched) {
      const last = history.at(-1);
      if (last?.name === 'quality_report') {
        const raw = JSON.stringify(last.result);
        this.qualityReportText = raw ? raw.slice(0, MAX_TEXT) : undefined;
      }
      this.qualityReportDispatched = false;
      void this.startReviewPass(prompt);
    } else if (this.dispatched) {
      const last = history.at(-1);
      this.dispatched.answer(this.result(last?.name ?? '', last?.args ?? {}, last?.result));
      this.dispatched = undefined;
    }
    if (!this.started) {
      this.started = true;
      void this.startBuildPass(prompt);
    }
    for (;;) {
      const item = this.queue.shift();
      if (item) {
        this.dispatched = item;
        this.edited ||= !READ_TOOLS.has(item.call.name);
        this.variants ||= item.call.name === START_VARIANT;
        return item.call;
      }
      if (this.qualityReportPending && !this.dispatched) {
        this.qualityReportPending = false;
        this.qualityReportDispatched = true;
        return { name: 'quality_report', args: {} };
      }
      if (this.failure) throw this.failure;
      if (this.finished) return null;
      await new Promise<void>((resolve) => { this.wake = resolve; });
    }
  }

  close(): void {
    if (this.controller.signal.aborted) return;
    this.controller.abort();
    for (const item of [this.dispatched, ...this.queue.splice(0)]) item?.answer(mcpText('The run has ended.', true));
    this.dispatched = undefined;
    this.finished = true;
    this.qualityReportPending = false;
    this.qualityReportDispatched = false;
    this.notify();
  }

  private async cleanupDir(): Promise<void> {
    const dir = this.dir;
    this.dir = undefined;
    if (dir) await rm(dir, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
  }

  private async startBuildPass(prompt: string): Promise<void> {
    let handedOff = false;
    try {
      this.dir = await mkdtemp(join(tmpdir(), 'vbie-agent-'));
      if (this.controller.signal.aborted) return;
      this.options.onStage?.({
        stage: 'build',
        model: this.options.model || 'default',
        ...(this.options.effort ? { effort: this.options.effort } : {}),
      });
      await this.agent.run({
        mcpUrl: this.options.mcpUrl(this.token),
        tools: this.mcp.tools.map(({ name }) => name),
        instructions: this.options.instructions,
        prompt: this.buildPrompt(prompt),
        ...(this.options.model ? { model: this.options.model } : {}),
        ...(this.options.effort ? { effort: this.options.effort } : {}),
        cwd: this.dir,
        onDelta: (delta) => {
          if (delta.channel === 'assistant' && delta.text) {
            this.buildSummary = (this.buildSummary + delta.text).slice(-MAX_SUMMARY);
          }
          this.options.onDelta?.(delta);
        },
        onUsage: (usage) => this.options.onUsage?.(usage),
        signal: this.controller.signal,
      });
      if (this.controller.signal.aborted) return;
      if (this.variants) return;
      if (!this.edited && this.mcp.tools.some(({ name }) => name === ASK_USER)) return; // The pass only talked.
      handedOff = true;
      if (this.hasQualityTool) {
        this.qualityReportPending = true;
        this.notify();
      } else {
        await this.startReviewPass(prompt);
      }
    } catch (error) {
      if (!this.controller.signal.aborted) this.failure = error instanceof Error ? error : new Error('cliFailed');
    } finally {
      if (!handedOff) {
        this.finished = true;
        await this.cleanupDir();
        this.notify();
      }
    }
  }

  private async startReviewPass(prompt: string): Promise<void> {
    try {
      if (this.controller.signal.aborted || !this.dir) return;
      this.options.onStage?.({
        stage: 'review',
        model: this.options.reviewModel || 'default',
        ...(this.options.reviewEffort ? { effort: this.options.reviewEffort } : {}),
      });
      await this.agent.run({
        mcpUrl: this.options.mcpUrl(this.token),
        tools: this.mcp.tools.map(({ name }) => name),
        instructions: this.options.instructions,
        prompt: this.reviewPrompt(prompt),
        ...(this.options.reviewModel ? { model: this.options.reviewModel } : {}),
        ...(this.options.reviewEffort ? { effort: this.options.reviewEffort } : {}),
        cwd: this.dir,
        onDelta: (delta) => this.options.onDelta?.(delta),
        onUsage: (usage) => this.options.onUsage?.(usage),
        signal: this.controller.signal,
      });
    } catch (error) {
      if (!this.controller.signal.aborted) this.failure = error instanceof Error ? error : new Error('cliFailed');
    } finally {
      this.finished = true;
      await this.cleanupDir();
      this.notify();
    }
  }

  private notify(): void {
    const wake = this.wake;
    this.wake = undefined;
    wake?.();
  }

  private buildPrompt(prompt: string): string {
    const parts: string[] = [];
    const history = this.options.history ?? [];
    if (history.length) {
      parts.push('Earlier in this chat:', ...history.map(({ role, text }) => `${role === 'user' ? 'User' : 'You'}: ${text}`), '');
    }
    parts.push(...cliReferencePrompt(this.options.references ?? []));
    parts.push(prompt);
    return parts.join('\n');
  }

  private reviewPrompt(prompt: string): string {
    const parts = [
      'REVIEW AND FIX PASS: A previous build pass already edited the document for the request below.',
      'Inspect the current draft, fix every failing quality_report metric, validate motion warning, or visual defect, then run quality_report and validate again before finishing.',
      '',
      ...cliReferencePrompt(this.options.references ?? []),
      'Original request:',
      prompt,
    ];
    if (this.buildSummary.trim()) {
      parts.push('', 'Summary from build pass:', this.buildSummary.trim());
    }
    if (this.qualityReportText) {
      parts.push('', 'Latest quality_report:', this.qualityReportText);
    }
    return parts.join('\n');
  }

  private reference(index: unknown): McpToolResult {
    const frame = Number.isInteger(index) ? this.options.references?.[index as number] : undefined;
    if (!frame) return mcpText('No reference image has that index.', true);
    const { mimeType, data } = referenceImageData(frame.image);
    return { content: [{ type: 'image', data, mimeType }] };
  }

  private result(name: string, args: Record<string, unknown>, result: unknown): McpToolResult {
    const failed = object(result) && result.kind === 'json' && object(result.value) && 'error' in result.value;
    if (name === START_VARIANT) this.images = 0; // every variant gets the full share of previews
    if (RENDER_TOOLS.has(name) && object(result) && result.kind === 'png' && typeof result.base64 === 'string') {
      if (this.images < MAX_IMAGES) {
        const image = previewPng(result.base64);
        if (image) {
          this.images++;
          const count = name === 'render_strip' ? Number(args.count) : (Array.isArray(args.steps) ? args.steps.length : 0);
          const metric = (name === 'render_strip' || name === 'render_state_machine') ? stripMotionDelta(result.base64, count) : null;
          const note = metric ? ` maxMeanDiff=${metric.maxMeanDiff}${metric.staticFrames ? ' (almost no visible motion)' : ''}.` : '';
          return { content: [{ type: 'text', text: `Preview from ${name}.${note}` }, { type: 'image', data: image, mimeType: 'image/png' }] };
        }
      }
      return mcpText(`Rendered PNG from ${name} (${result.base64.length} base64 chars; image limit reached).`);
    }
    const raw = JSON.stringify(result);
    if (raw === undefined) return mcpText('null', failed);
    return mcpText(raw.length <= MAX_TEXT ? raw : JSON.stringify({ truncated: true, byteLength: Buffer.byteLength(raw) }), failed);
  }
}
