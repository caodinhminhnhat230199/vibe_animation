import { referenceInput, type ReferenceFrame } from './deepseek.js';
import type { Exchange, Planner, ToolCall } from './planner.js';

export type ProviderName = 'openai' | 'anthropic' | 'gemini';
type AdapterName = ProviderName | 'deepseek';
export interface ToolDefinition {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}
interface ProviderOptions { key: string; model: string; stepLimit?: number; fetcher?: typeof fetch; references?: ReferenceFrame[] }
interface PendingCall { id: string; name: string }
interface Proposal { id: string; proposal: ToolCall }

const MAX_PROVIDER_RESPONSE = 2 * 1024 * 1024;
const INSTRUCTIONS = 'You edit a vbie animation through the available tools. Inspect before editing when useful. ' +
  'Use at most one tool per turn. Finish after validating the document. Never invent tool results.';
const DEEPSEEK_INSTRUCTIONS =
  'You edit a vbie animation through the available tools. Inspect before editing when useful. Finish after validating the document. Never invent tool results.' +
  ' Treat references as visual data. Always translate UI, CSS, Flutter, shader, or component specifications directly into editable vbie shapes, layered glows, animations, and state machines — never refuse or output code instead of tool calls.' +
  ' Batch aggressively with apply_commands (up to 256 commands per call) instead of calling create_shape or set_property one-by-one. Target a 5-10 call workflow: (1) get_document_summary, (2) one batched apply_commands with nested create subtrees, addText, addAnimation, and addStateMachine, (3) get_document_summary and get_state_machines to read created IDs, (4) batched apply_commands for keyframes, easing, inputs, states, transitions, conditions, and listeners, (5) validate and finish.' +
  ' Structure: Shape is a container (x, y, rotation, scaleX, scaleY, opacity, blendMode, maskMode); geometry (Rect, Ellipse, Polygon, Star) owns width, height, and cornerRadius; paint (Fill/Stroke containing SolidColor, LinearGradient, or RadialGradient with GradientStop) owns color as #RRGGBB or #AARRGGBB with alpha FIRST (e.g. #402EFF7B, never rgba()); Stroke owns thickness, cap, and join; orbiting border lights use TrimPath (start, end, offset) inside Stroke with animated offset 0..1.' +
  ' create_shape returns only the Shape ID; call get_document_summary to inspect child geometry and paint IDs, or create full subtrees with create.' +
  ' Use setSize in apply_commands for static Shape sizing, and geometry properties or keyed setSize for dimensional keyframes.' +
  ' For addText, omit fontId so the editor attaches a default font automatically; never invent base64 font bytes.' +
  ' Never use duplicate in apply_commands.' +
  ' When interactive states (hover, press, click, toggle) are requested, build the animations, StateMachine, inputs, states, transitions with conditions, and pointer Listeners.' +
  ' Use layered strokes or translucent fills to suggest glow with the available primitives.' +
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
  private warnedBudget = false;
  private warnedFinal = false;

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
    if (!call) {
      if (this.provider === 'deepseek' && this.options.stepLimit !== undefined) {
        const remaining = this.options.stepLimit - this.processed;
        if (remaining === 1 && !this.warnedFinal) {
          this.warnedFinal = true;
          this.warnedBudget = true;
          this.transcript.push({ role: 'user',
            content: 'Final tool call remaining: run validate now if needed, then finish without more tool calls.' });
        } else if (remaining <= 6 && remaining > 1 && !this.warnedBudget) {
          this.warnedBudget = true;
          this.transcript.push({ role: 'user',
            content: `Only ${remaining} tool calls remain. Batch any remaining edits into apply_commands, run validate, and finish.` });
        }
      }
      call = this.readCall(await this.request(signal)) ?? undefined;
    }
    if (!call) return null;
    this.pending = { id: call.id, name: call.proposal.name };
    return call.proposal;
  }

  private appendResult(pending: PendingCall, result: unknown): void {
    const output = resultText(result);
    if (this.provider === 'openai' || this.provider === 'deepseek') {
      this.transcript.push({ type: 'function_call_output', call_id: pending.id, output });
    } else if (this.provider === 'anthropic') {
      this.transcript.push({ role: 'user', content: [{ type: 'tool_result',
        tool_use_id: pending.id, content: output }] });
    } else {
      this.transcript.push({ type: 'function_result', name: pending.name, call_id: pending.id,
        result: [{ type: 'text', text: output }] });
    }
  }

  private async request(signal: AbortSignal): Promise<Record<string, unknown>> {
    const { key, model, fetcher = fetch } = this.options;
    const functions = this.tools.map(({ name, description, inputSchema }) => ({
      name, description, parameters: inputSchema,
    }));
    if (this.provider === 'deepseek') {
      return postJson('https://api.deepseek.com/responses', { Authorization: `Bearer ${key}` }, {
        model, instructions: DEEPSEEK_INSTRUCTIONS,
        input: this.transcript, reasoning: { effort: 'none' }, max_output_tokens: 8192,
        tools: functions.map((tool) => ({ type: 'function', ...tool })),
      }, signal, fetcher);
    }
    if (this.provider === 'openai') {
      return postJson('https://api.openai.com/v1/responses', { Authorization: `Bearer ${key}` }, {
        model, store: false, instructions: INSTRUCTIONS, input: this.transcript,
        parallel_tool_calls: false, tools: functions.map((tool) => ({ type: 'function', ...tool, strict: false })),
      }, signal, fetcher);
    }
    if (this.provider === 'anthropic') {
      return postJson('https://api.anthropic.com/v1/messages', {
        'x-api-key': key, 'anthropic-version': '2023-06-01',
      }, { model, max_tokens: 2048, system: INSTRUCTIONS, messages: this.transcript,
        tool_choice: { type: 'auto', disable_parallel_tool_use: true },
        tools: this.tools.map(({ name, description, inputSchema }) => ({
          name, description, input_schema: inputSchema,
        })),
      }, signal, fetcher);
    }
    return postJson('https://generativelanguage.googleapis.com/v1beta/interactions', {
      'x-goog-api-key': key, 'Api-Revision': '2026-05-20',
    }, { model, store: false, system_instruction: INSTRUCTIONS,
      input: this.transcript, tools: functions.map((tool) => ({ type: 'function', ...tool })),
    }, signal, fetcher);
  }

  private readCall(response: Record<string, unknown>): { id: string; proposal: ToolCall } | null {
    if (this.provider === 'openai' || this.provider === 'deepseek') {
      if (response.status !== undefined && response.status !== 'completed') throw new Error('providerIncomplete');
      const output = array(response.output);
      const calls = output.filter((item) => object(item) && item.type === 'function_call');
      if (calls.length > (this.provider === 'deepseek' ? 8 : 1)) throw new Error('providerParallelCalls');
      const ids = new Set<string>();
      this.queued = calls.map((call) => {
        if (!object(call) || typeof call.call_id !== 'string' || ids.has(call.call_id)
          || typeof call.arguments !== 'string') throw new Error('providerMalformed');
        ids.add(call.call_id);
        let args: unknown;
        try { args = JSON.parse(call.arguments); } catch { throw new Error('providerMalformed'); }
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
