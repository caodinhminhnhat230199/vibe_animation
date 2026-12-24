/**
 * Plans with an agent CLI the user is logged into on this machine (Claude Code, Codex, Antigravity). The CLI
 * runs its own loop and calls the editor tools through this run's MCP endpoint; each call becomes the
 * gateway's next proposal, and its result answers the call once the browser has run it.
 */
import { randomBytes } from 'node:crypto';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { START_VARIANT } from './ask-user.js';
import type { ChatHistoryItem, ReferenceFrame } from './deepseek.js';
import { referenceImageData, referenceLabel } from './deepseek.js';
import type { McpContent, McpHandler, McpTool, McpToolResult } from './mcp.js';
import type { Exchange, Planner, ToolCall } from './planner.js';
import { previewPng, stripMotionDelta } from './png.js';
import { VIDEO_MOTION_GUIDANCE } from './recipes.js';
import type { StepUsage, StreamDelta } from './stream.js';

export function cliReferencePrompt(references: readonly ReferenceFrame[]): string[] {
  if (!references.length) return [];
  const intro = `The user attached ${references.length} reference image(s): `
    + `${references.map((frame, index) => referenceLabel(frame, index)).join('; ')}. View them with get_reference.`;
  return references.some((frame) => frame.timing?.includes('Trajectories (norm x,y):'))
    ? [intro, VIDEO_MOTION_GUIDANCE, '']
    : [intro, ''];
}

export interface CliLaunch {
  mcpUrl: string;
  /** The names of the run's MCP tools. */
  tools: readonly string[];
  instructions: string;
  prompt: string;
  model?: string;
  effort?: string;
  /** An empty folder of its own; removed after the run. */
  cwd: string;
  onDelta: (delta: StreamDelta) => void;
  /** Token use the CLI reports for the run, when it does (Claude Code, Codex, Antigravity). */
  onUsage: (usage: StepUsage) => void;
  signal: AbortSignal;
}
export interface CliAgent { label: string; run(launch: CliLaunch): Promise<void> }
export interface CliPlannerOptions {
  instructions: string;
  /** This run's MCP endpoint for a token. */
  mcpUrl: (token: string) => string;
  model?: string;
  effort?: string;
  references?: ReferenceFrame[];
  history?: ChatHistoryItem[];
  onDelta?: (delta: StreamDelta) => void;
  onUsage?: (usage: StepUsage) => void;
}

const RENDER_TOOLS = new Set(['render_frame', 'render_strip', 'render_state_machine', 'verify_motion']);
/** Render results that go back as images; later ones are summarized as text. */
const MAX_IMAGES = 12;
const MAX_TEXT = 65_536;

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

interface Queued { call: ToolCall; answer: (result: McpToolResult) => void }

export class CliPlanner implements Planner {
  /** Names this run's MCP endpoint; the gateway routes `/mcp/<token>` here. */
  readonly token = randomBytes(24).toString('hex');
  readonly mcp: McpHandler;
  private readonly queue: Queued[] = [];
  private dispatched?: Queued;
  private wake?: () => void;
  private started = false;
  private finished = false;
  private failure?: Error;
  private images = 0;
  private dir?: string;
  private readonly controller = new AbortController();

  constructor(private readonly agent: CliAgent, tools: readonly McpTool[], private readonly options: CliPlannerOptions) {
    const references = options.references ?? [];
    const reference: McpTool[] = references.length ? [{
      name: 'get_reference',
      description: `Show one of the ${references.length} reference images the user attached (index 0..${references.length - 1}).`,
      inputSchema: { type: 'object', properties: { index: { type: 'integer', minimum: 0, maximum: references.length - 1 } },
        required: ['index'] },
    }] : [];
    this.mcp = {
      tools: [...tools, ...reference],
      call: (name, args) => {
        if (name === 'get_reference') return Promise.resolve(this.reference(args.index));
        if (this.finished || this.controller.signal.aborted) return Promise.resolve(text('The run has ended.', true));
        return new Promise((answer) => {
          this.queue.push({ call: { name, args }, answer });
          this.notify();
        });
      },
    };
  }

  describe(prompt: string): string { return `${this.agent.label} plan for: ${prompt.slice(0, 120)}`; }

  async next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null> {
    signal.addEventListener('abort', () => this.close(), { once: true });
    if (this.dispatched) {
      const last = history.at(-1);
      this.dispatched.answer(this.result(last?.name ?? '', last?.args ?? {}, last?.result));
      this.dispatched = undefined;
    }
    if (!this.started) {
      this.started = true;
      void this.start(prompt);
    }
    for (;;) {
      const item = this.queue.shift();
      if (item) {
        this.dispatched = item;
        return item.call;
      }
      if (this.failure) throw this.failure;
      if (this.finished) return null;
      await new Promise<void>((resolve) => { this.wake = resolve; });
    }
  }

  /** Stops the CLI (its folder goes once it exits); pending tool calls get an error. */
  close(): void {
    if (this.controller.signal.aborted) return;
    this.controller.abort();
    for (const item of [this.dispatched, ...this.queue.splice(0)]) item?.answer(text('The run has ended.', true));
    this.dispatched = undefined;
    this.finished = true;
    this.notify();
  }

  private async start(prompt: string): Promise<void> {
    try {
      this.dir = await mkdtemp(join(tmpdir(), 'vbie-agent-'));
      if (!this.controller.signal.aborted) {
        await this.agent.run({
          mcpUrl: this.options.mcpUrl(this.token), tools: this.mcp.tools.map(({ name }) => name),
          instructions: this.options.instructions, prompt: this.prompt(prompt),
          ...(this.options.model ? { model: this.options.model } : {}),
          ...(this.options.effort ? { effort: this.options.effort } : {}),
          cwd: this.dir, onDelta: (delta) => this.options.onDelta?.(delta), onUsage: (usage) => this.options.onUsage?.(usage),
          signal: this.controller.signal,
        });
      }
    } catch (error) {
      if (!this.controller.signal.aborted) this.failure = error instanceof Error ? error : new Error('cliFailed');
    } finally {
      // Removed only after the CLI exited, so nothing can write into it again.
      if (this.dir) await rm(this.dir, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
    }
    this.finished = true;
    this.notify();
  }

  private notify(): void {
    const wake = this.wake;
    this.wake = undefined;
    wake?.();
  }

  private prompt(prompt: string): string {
    const parts: string[] = [];
    const history = this.options.history ?? [];
    if (history.length) {
      parts.push('Earlier in this chat:', ...history.map(({ role, text: said }) => `${role === 'user' ? 'User' : 'You'}: ${said}`), '');
    }
    parts.push(...cliReferencePrompt(this.options.references ?? []));
    parts.push(prompt);
    return parts.join('\n');
  }

  private reference(index: unknown): McpToolResult {
    const frame = Number.isInteger(index) ? this.options.references?.[index as number] : undefined;
    if (!frame) return text('No reference image has that index.', true);
    const { mimeType, data } = referenceImageData(frame.image);
    return { content: [{ type: 'image', data, mimeType }] };
  }

  /** The browser's result (or the gateway's policy error) as MCP content. */
  private result(name: string, args: Record<string, unknown>, result: unknown): McpToolResult {
    const failed = object(result) && result.kind === 'json' && object(result.value) && 'error' in result.value;
    if (name === START_VARIANT) this.images = 0; // every variant gets the full share of previews
    if (RENDER_TOOLS.has(name) && object(result) && result.kind === 'png' && typeof result.base64 === 'string') {
      const count = name === 'render_strip' ? Number(args.count)
        : name === 'render_state_machine' && Array.isArray(args.steps) ? args.steps.length : 0;
      const motion = stripMotionDelta(result.base64, count);
      const note = motion ? motion.staticFrames
        ? ` WARNING: the frames show almost no visible motion (maxMeanDiff=${motion.maxMeanDiff}).`
        : ` Visible motion across frames: maxMeanDiff=${motion.maxMeanDiff}.` : '';
      const image = this.images < MAX_IMAGES ? previewPng(result.base64) : null;
      if (image) {
        this.images++;
        return { content: [{ type: 'text', text: `Draft preview from ${name}.${note}` }, { type: 'image', data: image, mimeType: 'image/png' }] };
      }
      return text(`Rendered (${result.base64.length} base64 chars); no more previews are sent this run.${note}`);
    }
    const raw = JSON.stringify(result) ?? 'null';
    return text(raw.length <= MAX_TEXT ? raw : JSON.stringify({ truncated: true, length: raw.length }), failed);
  }
}

function text(value: string, isError = false): McpToolResult {
  const content: McpContent[] = [{ type: 'text', text: value }];
  return isError ? { content, isError } : { content };
}
