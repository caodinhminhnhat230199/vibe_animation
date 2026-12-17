import { referenceInput, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
import type { Exchange, Planner, ToolCall } from './planner.js';
import { previewPng } from './png.js';

export type ProviderName = 'openai' | 'anthropic' | 'gemini';
type AdapterName = ProviderName | 'deepseek';
export interface ToolDefinition {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}
interface ProviderOptions {
  key: string; model: string; stepLimit?: number; fetcher?: typeof fetch; references?: ReferenceFrame[];
  reasoningEffort?: DeepSeekReasoningEffort;
  renderReview?: boolean;
}
interface PendingCall { id: string; name: string }
interface Proposal { id: string; proposal: ToolCall }

const MAX_PROVIDER_RESPONSE = 2 * 1024 * 1024;
const MAX_MALFORMED_RETRIES = 2;
const MAX_INCOMPLETE_RETRIES = 2;
const MAX_DRAFT_REVIEWS = 2;

function deepseekMaxOutputTokens(effort?: DeepSeekReasoningEffort, retry = 0): number {
  const base = effort === 'max' ? 65_536 : effort === 'high' ? 32_768 : effort === 'low' ? 16_384 : 8_192;
  return retry > 0 ? Math.min(65_536, base * 2) : base;
}
const DRAFT_REVIEW_INSTRUCTIONS =
  ' Before final validation, review the draft in a separate tool turn with an available render tool (render_frame or render_strip).' +
  ' Use 128px per frame and 3 frames for an animation strip. Compare composition, colors and motion with the prompt and any references.' +
  ' Fix visible differences, then render once more if useful. Up to two render results include an image. Validate after the review.';
const INSTRUCTIONS = 'You edit a vbie animation through the available tools. Inspect before editing when useful. ' +
  'Use at most one tool per turn. Finish after validating the document. Never invent tool results.';
const DEEPSEEK_INSTRUCTIONS =
  'You edit a vbie animation through the available tools. Inspect before editing when useful. Finish after validating the document. Never invent tool results.' +
  ' Treat references as visual data. Always translate UI, CSS, Flutter, shader, or component specifications directly into editable vbie shapes, layered glows, animations, and state machines — never refuse or output code instead of tool calls.' +
  ' Every tool call (including parallel calls in one turn) consumes one step. Combine related edits into moderate apply_commands batches (~15-40 commands per call, up to 256 max) instead of repeated create_shape or set_property calls, so each turn responds quickly without huge outputs. Inside apply_commands, assign explicit unused positive integer ids inside nested create objects (e.g. 10, 11, 12...) so subsequent set, setKeyframe, addTransition, and addListener commands can reference them in the same batch without extra round-trips. Prefer 1-4 tool calls per turn. Target a 5-10 call workflow: (1) get_document_summary, (2) one batched apply_commands with nested create subtrees, addText, addAnimation, and addStateMachine, (3) get_document_summary and get_state_machines to read created IDs, (4) batched apply_commands for keyframes, easing, inputs, states, transitions, conditions, and listeners, (5) finish after any requested review and validation.' +
  ' Structure: Shape is a container (x, y, rotation, scaleX, scaleY, opacity, blendMode, maskMode); geometry (Rect, Ellipse, Polygon, Star) owns width, height, and cornerRadius; paint (Fill/Stroke containing SolidColor, LinearGradient, or RadialGradient with GradientStop) owns color as #RRGGBB or #AARRGGBB with alpha FIRST (e.g. #402EFF7B, never rgba()); Stroke owns thickness, cap, and join; orbiting border lights use TrimPath (start, end, offset) inside Stroke with animated offset 0..1.' +
  ' create_shape returns only the Shape ID; call get_document_summary to inspect child geometry and paint IDs, or create full subtrees with create.' +
  ' Use setSize in apply_commands for static Shape sizing, and geometry properties or keyed setSize for dimensional keyframes.' +
  ' For addText, omit fontId so the editor attaches a default font automatically; never invent base64 font bytes.' +
  ' Never use duplicate in apply_commands.' +
  ' When interactive states (hover, press, click, toggle) are requested, build the animations, StateMachine, inputs, states, transitions with conditions, and pointer Listeners.' +
  ' Enums: addListener pointerEvent is down|up|enter|exit|move and setBool change is setTrue|setFalse|toggle (never true/false); addCondition operator is equal|notEqual|less|lessOrEqual|greater|greaterOrEqual; addAnimation loop is oneShot|loop|pingPong; Text align is left|center|right; Stroke cap is butt|round|square and join is miter|round|bevel; TrimPath mode is sequential|synchronized.' +
  ' For real blur or neon glow (format 1.5), set effectMode ("none"|"blur"|"glow"), effectRadius (0..32), and effectColor (#AARRGGBB) directly on Group, Bone, Shape, Image, or Text (optionally combined with layered strokes for brighter cores).' +
  ' For complex vector art, when import_svg is available, use it with a viewBox, explicit paths and named groups for independently moving parts, then query their IDs.' +
  ' With a still image, use trace_reference when available and requested to reproduce flat-color art as editable paths.' +
  ' For a painted character, when import_reference_parts is available, outline each moving part in normalized image coordinates, name its layer, and put its pivot at the joint. Import parent parts before children and animate the returned bone IDs.' +
  ' Place originX/originY at each joint in local coordinates and compensate x/y to preserve the resting pose.' +
  ' For smooth bending use a short Bone chain and Skin on a PointsPath. Inspect get_rig and blend weights across neighboring bones.' +
  ' Ease moves with cubic interpolation, use spring for settling, and delay secondary motion along a chain for follow-through.' +
  ' Match the starting and ending poses of loops and use an intermediate pose to show the motion clearly.' +
  ' If a tool returns error, the call was rejected. Inspect the affected objects, correct the arguments, and retry before finishing.' +
  ' Batch commands whose IDs are known, then validate the final draft.';

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function array(value: unknown): unknown[] {
  if (!Array.isArray(value)) throw new Error('providerMalformed');
  return value;
}

function toolCall(name: unknown, args: unknown): ToolCall {
  if (typeof name !== 'string' || !object(args)) throw new Error('providerMalformed');
  return { name, args };
}

function deepseekToolSchema(tool: ToolDefinition): Record<string, unknown> {
  if (tool.name !== 'apply_commands') return tool.inputSchema;
  const { properties } = tool.inputSchema;
  if (!object(properties) || !object(properties.commands) || !object(properties.commands.items)) return tool.inputSchema;
  const { items } = properties.commands;
  if (!Array.isArray(items.oneOf)) return tool.inputSchema;
  return {
    ...tool.inputSchema,
    properties: {
      ...properties,
      commands: {
        ...properties.commands,
        items: {
          ...items,
          oneOf: items.oneOf.filter((entry) => !object(entry) || !object(entry.properties)
            || !object(entry.properties.op) || entry.properties.op.const !== 'duplicate'),
        },
      },
    },
  };
}

function resultText(value: unknown): string {
  if (object(value) && value.kind === 'png' && typeof value.base64 === 'string') {
    return JSON.stringify({ kind: 'png', base64Length: value.base64.length });
  }
  const raw = JSON.stringify(value);
  if (raw === undefined) return 'null';
  return raw.length <= 65_536 ? raw : JSON.stringify({ truncated: true, byteLength: Buffer.byteLength(raw) });
}

async function postJson(url: string, keyHeader: Record<string, string>, payload: unknown,
  signal: AbortSignal, fetcher: typeof fetch): Promise<Record<string, unknown>> {
  const requestBody = JSON.stringify(payload);
  if (Buffer.byteLength(requestBody) > MAX_PROVIDER_RESPONSE) throw new Error('providerContextTooLarge');
  let response: Response;
  try {
    response = await fetcher(url, { method: 'POST', headers: {
      'content-type': 'application/json', ...keyHeader,
    }, body: requestBody, signal, redirect: 'error' });
  } catch {
    throw new Error(signal.aborted ? 'providerAborted' : 'providerUnavailable');
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`providerHttp${response.status}`);
  }
  if (!response.body) throw new Error('providerMalformed');
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > MAX_PROVIDER_RESPONSE) throw new Error('providerResponseTooLarge');
      chunks.push(value);
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
  try {
    const parsed: unknown = JSON.parse(Buffer.concat(chunks).toString('utf8'));
    if (object(parsed)) return parsed;
  } catch { /* Fail closed below. */ }
  throw new Error('providerMalformed');
}

/** A fresh planner is created for each run; only call IDs and bounded model context live here. */
export class ProviderPlanner implements Planner {
  private transcript: unknown[] = [];
  private pending?: PendingCall;
  private processed = 0;
  private queued: Proposal[] = [];
  private malformedRetries = 0;
  private incompleteRetries = 0;
  private retryInstruction = '';
  private draftReviews = 0;

  constructor(private readonly provider: AdapterName, private readonly tools: ToolDefinition[],
    private readonly options: ProviderOptions) {}

  describe(): string { return `Plan with ${this.provider}`; }

  async next(prompt: string, history: readonly Exchange[], signal: AbortSignal): Promise<ToolCall | null> {
    if (history.length !== this.processed && history.length !== this.processed + 1) {
      throw new Error('providerHistoryMismatch');
    }
    if (history.length === this.processed + 1) {
      if (!this.pending) throw new Error('providerHistoryMismatch');
      const exchange = history.at(-1);
      if (!exchange || exchange.name !== this.pending.name) throw new Error('providerHistoryMismatch');
      this.appendResult(this.pending, exchange.result);
      if (this.provider === 'deepseek' && object(exchange.result) && exchange.result.kind === 'json'
        && object(exchange.result.value) && 'error' in exchange.result.value) {
        for (const { id, proposal } of this.queued) {
          this.appendResult({ id, name: proposal.name }, { kind: 'json',
            value: { error: { code: 'skipped', message: 'Replan after the previous rejected tool call.' } } });
        }
        this.queued = [];
      }
      this.pending = undefined;
      this.processed++;
    } else if (this.pending) {
      throw new Error('providerHistoryMismatch');
    }
    if (this.transcript.length === 0) {
      this.transcript.push(this.provider === 'deepseek' ? referenceInput(prompt, this.options.references ?? [])
        : this.provider === 'openai' ? { role: 'user', content: prompt }
        : this.provider === 'anthropic' ? { role: 'user', content: prompt }
          : { type: 'user_input', content: [{ type: 'text', text: prompt }] });
    }
    let call = this.queued.shift();
    while (!call) {
      const outcome = this.readCall(await this.request(signal));
      if (outcome === 'retry') continue;
      call = outcome ?? undefined;
      break;
    }
    if (!call) return null;
    this.pending = { id: call.id, name: call.proposal.name };
    return call.proposal;
  }

  private deepseekInstructions(): string {
    const instructions = DEEPSEEK_INSTRUCTIONS + this.reviewInstructions()
      + (this.retryInstruction ? ` ${this.retryInstruction}` : '');
    if (this.options.stepLimit === undefined) return instructions;
    const remaining = this.options.stepLimit - this.processed;
    if (remaining <= 2) {
      return `${instructions} Final steps remaining: run validate now if needed, then stop calling tools.`;
    }
    if (remaining <= 16) {
      return `${instructions} Only ${remaining} tool calls remain. Batch all remaining edits into one apply_commands call, run validate, and stop.`;
    }
    return instructions;
  }

  private appendResult(pending: PendingCall, result: unknown): void {
    const image = this.draftImage(pending.name, result);
    const text = image ? `Current draft preview from ${pending.name}` : resultText(result);
    if (this.provider === 'openai' || this.provider === 'deepseek') {
      const output = image ? [
        { type: 'input_text', text },
        { type: 'input_image', image_url: `data:image/png;base64,${image}` },
      ] : text;
      this.transcript.push({ type: 'function_call_output', call_id: pending.id, output });
    } else if (this.provider === 'anthropic') {
      const content = image ? [
        { type: 'text', text },
        { type: 'image', source: { type: 'base64', media_type: 'image/png', data: image } },
      ] : text;
      this.transcript.push({ role: 'user', content: [{ type: 'tool_result',
        tool_use_id: pending.id, content }] });
    } else {
      const content = [{ type: 'text', text }];
      this.transcript.push({ type: 'function_result', name: pending.name, call_id: pending.id,
        result: image ? [...content, { type: 'image', mime_type: 'image/png', data: image }] : content });
    }
  }

  private reviewsRenders(): boolean {
    return this.provider === 'deepseek'
      ? this.options.model === 'deepseek-flash' && this.options.renderReview !== false
      : this.options.renderReview === true;
  }

  private reviewInstructions(): string {
    return this.reviewsRenders() && this.tools.some(({ name }) => name === 'render_frame' || name === 'render_strip')
      ? DRAFT_REVIEW_INSTRUCTIONS : '';
  }

  private draftImage(name: string, result: unknown): string | null {
    if (!this.reviewsRenders() || this.draftReviews >= MAX_DRAFT_REVIEWS
      || (name !== 'render_frame' && name !== 'render_strip') || !object(result)
      || result.kind !== 'png' || typeof result.base64 !== 'string') return null;
    const image = previewPng(result.base64);
    if (!image) return null;
    this.draftReviews++;
    return image;
  }

  private async request(signal: AbortSignal): Promise<Record<string, unknown>> {
    const { key, model, fetcher = fetch } = this.options;
    const instructions = INSTRUCTIONS + this.reviewInstructions();
    const functions = this.tools.map(({ name, description, inputSchema }) => ({
      name, description, parameters: inputSchema,
    }));
    if (this.provider === 'deepseek') {
      const deepseekTools = this.tools.map((tool) => ({
        type: 'function',
        name: tool.name,
        description: tool.description,
        parameters: deepseekToolSchema(tool),
      }));
      return postJson('https://api.deepseek.com/responses', { Authorization: `Bearer ${key}` }, {
        model, instructions: this.deepseekInstructions(),
        input: this.transcript, reasoning: { effort: this.options.reasoningEffort ?? 'none' },
        max_output_tokens: deepseekMaxOutputTokens(this.options.reasoningEffort, this.incompleteRetries),
        tools: deepseekTools,
      }, signal, fetcher);
    }
    if (this.provider === 'openai') {
      return postJson('https://api.openai.com/v1/responses', { Authorization: `Bearer ${key}` }, {
        model, store: false, instructions, input: this.transcript,
        parallel_tool_calls: false, tools: functions.map((tool) => ({ type: 'function', ...tool, strict: false })),
      }, signal, fetcher);
    }
    if (this.provider === 'anthropic') {
      return postJson('https://api.anthropic.com/v1/messages', {
        'x-api-key': key, 'anthropic-version': '2023-06-01',
      }, { model, max_tokens: 2048, system: instructions, messages: this.transcript,
        tool_choice: { type: 'auto', disable_parallel_tool_use: true },
        tools: this.tools.map(({ name, description, inputSchema }) => ({
          name, description, input_schema: inputSchema,
        })),
      }, signal, fetcher);
    }
    return postJson('https://generativelanguage.googleapis.com/v1beta/interactions', {
      'x-goog-api-key': key, 'Api-Revision': '2026-05-20',
    }, { model, store: false, system_instruction: instructions,
      input: this.transcript, tools: functions.map((tool) => ({ type: 'function', ...tool })),
    }, signal, fetcher);
  }

  private readCall(response: Record<string, unknown>): { id: string; proposal: ToolCall } | 'retry' | null {
    if (this.provider === 'deepseek') {
      if (response.status !== undefined && response.status !== 'completed') {
        const truncated = response.status === 'incomplete' && object(response.incomplete_details)
          && response.incomplete_details.reason === 'max_output_tokens';
        if (truncated && this.incompleteRetries < MAX_INCOMPLETE_RETRIES) {
          this.incompleteRetries++;
          this.retryInstruction =
            'Your previous turn hit the output token limit before completing. Keep reasoning concise and split large SVGs or apply_commands batches into smaller tool calls.';
          return 'retry';
        }
        throw new Error('providerIncomplete');
      }
      const output = array(response.output);
      const calls = output.filter((item) => object(item) && item.type === 'function_call');
      if (calls.length > 32) throw new Error('providerParallelCalls');
      const ids = new Set<string>();
      const parsed = calls.map((call) => {
        if (!object(call) || typeof call.call_id !== 'string' || ids.has(call.call_id)
          || typeof call.name !== 'string') throw new Error('providerMalformed');
        ids.add(call.call_id);
        let args: unknown;
        if (object(call.arguments)) args = call.arguments;
        else if (typeof call.arguments === 'string') {
          const rawArgs = call.arguments.trim();
          try { args = rawArgs ? JSON.parse(rawArgs) : {}; } catch { args = null; }
        }
        return object(args)
          ? { id: call.call_id, name: call.name, proposal: { name: call.name, args } }
          : { id: call.call_id, name: call.name, proposal: null };
      });
      if (parsed.some(({ proposal }) => !proposal)) {
        if (this.malformedRetries >= MAX_MALFORMED_RETRIES) throw new Error('providerMalformed');
        this.malformedRetries++;
        this.transcript.push(...output);
        for (const { id, name, proposal } of parsed) {
          this.appendResult({ id, name }, { kind: 'json', value: { error: proposal
            ? { code: 'skipped', message: 'Replan after malformed tool arguments.' }
            : { code: 'badArguments', message: 'Invalid JSON arguments for tool call. Emit valid JSON and retry with a smaller apply_commands batch.' } } });
        }
        return 'retry';
      }
      this.malformedRetries = 0;
      this.incompleteRetries = 0;
      this.retryInstruction = '';
      this.queued = parsed.map(({ id, proposal }) => ({ id, proposal: proposal! }));
      this.transcript.push(...output);
      return this.queued.shift() ?? null;
    }
    if (this.provider === 'openai') {
      if (response.status !== undefined && response.status !== 'completed') throw new Error('providerIncomplete');
      const output = array(response.output);
      const calls = output.filter((item) => object(item) && item.type === 'function_call');
      if (calls.length > 1) throw new Error('providerParallelCalls');
      const ids = new Set<string>();
      this.queued = calls.map((call) => {
        if (!object(call) || typeof call.call_id !== 'string' || ids.has(call.call_id)
          || typeof call.arguments !== 'string') throw new Error('providerMalformed');
        ids.add(call.call_id);
        const rawArgs = call.arguments.trim();
        let args: unknown;
        try { args = rawArgs ? JSON.parse(rawArgs) : {}; } catch { throw new Error('providerMalformed'); }
        return { id: call.call_id, proposal: toolCall(call.name, args) };
      });
      this.transcript.push(...output);
      return this.queued.shift() ?? null;
    }
    if (this.provider === 'anthropic') {
      if (response.stop_reason === 'max_tokens') throw new Error('providerIncomplete');
      const content = array(response.content);
      const calls = content.filter((item) => object(item) && item.type === 'tool_use');
      if (calls.length > 1) throw new Error('providerParallelCalls');
      this.transcript.push({ role: 'assistant', content });
      if (!calls.length) return null;
      const call = calls[0];
      if (!object(call) || typeof call.id !== 'string') throw new Error('providerMalformed');
      return { id: call.id, proposal: toolCall(call.name, call.input) };
    }
    if (response.status !== undefined && response.status !== 'completed'
      && response.status !== 'requires_action') throw new Error('providerIncomplete');
    const steps = array(response.steps);
    const calls = steps.filter((item) => object(item) && item.type === 'function_call');
    if (calls.length > 1) throw new Error('providerParallelCalls');
    this.transcript.push(...steps);
    if (!calls.length) return null;
    const call = calls[0];
    if (!object(call) || typeof call.id !== 'string') throw new Error('providerMalformed');
    return { id: call.id, proposal: toolCall(call.name, call.arguments) };
  }
}
