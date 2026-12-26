import type { ReferenceFrame } from './agent-reference';
import { isDraftChecklist, type DraftChecklist } from './draft-checklist';
import { originMismatchHint, type ReasoningEffort } from './agent-settings';
import type { LocalProvider } from './local-agents';
import type { AgentToolResult } from './types';

const RUN_BYTES = 40 * 1024 * 1024;
const UPLOAD_BYTES = 8 * 1024 * 1024;
const RUN_UPLOAD_BYTES = 32 * 1024 * 1024;
const LINE_CHARS = 9 * 1024 * 1024;
const STEPS = 12;
const DEEPSEEK_STEPS = 128;
/** The gateway tool that puts a question to the user instead of touching the document. */
const ASK_USER = 'ask_user';
/** The gateway tool that sets the drawing so far aside as one variant and clears the canvas for the next. */
const START_VARIANT = 'start_variant';
/** Runs a movement the user saved in this browser; offered when there is one. */
export const APPLY_SAVED_MOTION = 'apply_saved_motion';
/** How long a question waits for the user; the gateway and the agent apps wait a little longer. */
export const ANSWER_TIMEOUT_MS = 4.5 * 60_000;
const MAX_QUESTIONS = 3;
const UUID = /^[\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12}$/;

export interface ChatHistoryItem { role: 'user' | 'assistant'; text: string }

/** A live run: DeepSeek with the user's key, or (with `local`) an agent CLI signed in on this computer. */
export interface DeepSeekRequest {
  local?: LocalProvider;
  model: string;
  /** For `local`: the reasoning effort picked for the model; absent: the CLI's default. */
  effort?: string;
  apiKey: string;
  references: ReferenceFrame[];
  reasoningEffort?: ReasoningEffort;
  renderReview?: boolean;
  qualityMode?: boolean;
  history?: ChatHistoryItem[];
}

export interface AgentStageEvent {
  stage: 'build' | 'review';
  model: string;
  effort?: string;
}

export interface AgentUsageEvent {
  step: number;
  inputTokens: number;
  outputTokens: number;
  cachedTokens: number;
  elapsedMs: number;
}

export interface AgentRequest {
  url: string;
  prompt: string;
  tools: string[];
  deepseek?: DeepSeekRequest;
  signal: AbortSignal;
  execute(name: string, args: Record<string, unknown>): AgentToolResult;
  /** Shows a live model's question and resolves with the user's answer, or null when none came. */
  onAsk?(question: string, options: string[]): Promise<string | null>;
  /** The user's saved motions; `execute` runs `apply_saved_motion` with one of their names. */
  savedMotions?: { name: string; duration: number; loops: boolean }[];
  /** Starts the next variant of the draft, or answers with an error the agent can act on. */
  onVariant?(title: string): AgentToolResult;
  onPlan?(text: string): void;
  onChecklist?(checklist: DraftChecklist): void;
  onDelta?(channel: 'reasoning' | 'assistant', text: string): void;
  onUsage?(usage: AgentUsageEvent): void;
  onStage?(stage: AgentStageEvent): void;
  fetcher?: typeof fetch;
}

function invalid(): never { throw new Error('Invalid agent response'); }

function askedQuestion({ question, options = [] }: Record<string, unknown>): [string, string[]] {
  if (typeof question !== 'string' || !question.trim() || question.length > 500 || !Array.isArray(options)
    || options.length > 4 || !options.every((option) => typeof option === 'string' && option.length <= 120)) invalid();
  return [question, options as string[]];
}

function variantTitle({ title }: Record<string, unknown>): string {
  if (typeof title !== 'string' || !title.trim() || title.length > 60) invalid();
  return title.trim();
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

async function* lines(stream: ReadableStream<Uint8Array>, signal: AbortSignal) {
  const reader = stream.getReader();
  const stop = () => void reader.cancel().catch(() => {});
  signal.addEventListener('abort', stop, { once: true });
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let line = '';
  let received = 0;
  try {
    for (;;) {
      signal.throwIfAborted();
      const { value, done } = await reader.read();
      if (done) break;
      received += value.byteLength;
      if (received > RUN_BYTES) invalid();
      const chunks = decoder.decode(value, { stream: true }).split('\n');
      for (const [index, chunk] of chunks.entries()) {
        line += chunk;
        if (line.length > LINE_CHARS) invalid();
        if (index === chunks.length - 1) break;
        if (!line) invalid();
        const event: unknown = JSON.parse(line);
        if (!record(event)) invalid();
        yield event;
        line = '';
      }
    }
    if (line + decoder.decode()) invalid();
  } finally {
    signal.removeEventListener('abort', stop);
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
}

export function pngBase64(bytes: Uint8Array): string {
  let raw = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    raw += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(raw);
}

function checkRender(name: string, args: Record<string, unknown>) {
  if (name !== 'render_frame' && name !== 'render_strip' && name !== 'render_state_machine' && name !== 'verify_motion') return;
  const { width, height } = args;
  const count = name === 'render_strip'
    ? args.count
    : name === 'render_state_machine'
      ? (Array.isArray(args.steps) ? args.steps.length : 0)
      : name === 'verify_motion'
        ? (Array.isArray(args.times) ? args.times.length : Array.isArray(args.steps) ? args.steps.length : 0)
        : 1;
  if (typeof width !== 'number' || typeof height !== 'number' || typeof count !== 'number'
    || ![width, height, count].every((n) => Number.isInteger(n) && n > 0)
    || count > 16 || width * count + count - 1 > 8192 || height > 8192
    || (width * count + count - 1) * height > 1024 * 1024) invalid();
}

const ERROR_TEXT: Record<string, string> = {
  unsupportedPrompt: 'Try a supported request, such as “Animate a bouncing ball”.',
  mockSelectOneLayer: 'Select one layer before asking to rename it.',
  mockImageInvalid: 'The draft did not produce the expected visual change.',
  providerHttp400: 'The model rejected the request (HTTP 400).',
  providerHttp401: 'The model provider rejected the API key. Check the key in AI Settings.',
  providerHttp402: 'The model provider reports insufficient account balance.',
  providerHttp403: 'The model provider refused the request (HTTP 403).',
  providerHttp404: 'The model provider does not know this model (HTTP 404). Check the model in AI Settings.',
  providerHttp429: 'The model provider is rate-limiting requests. Try again shortly.',
  providerHttp500: 'The model provider returned a server error. Try again shortly.',
  providerHttp502: 'The model provider returned a server error. Try again shortly.',
  providerHttp503: 'The model provider returned a server error. Try again shortly.',
  providerHttp504: 'The model provider returned a server error. Try again shortly.',
  providerParallelCalls: 'The model proposed too many parallel tool calls in one turn. Try again.',
  providerMalformed: 'The model returned a malformed tool call. Try again.',
  providerResponseTooLarge: 'The model returned a single step larger than the gateway accepts (2 MiB of content). Try a smaller request or lower Reasoning effort.',
  toolDenied: 'The agent proposed a disallowed edit.',
  imageBudget: 'The agent requested a preview image larger than the allowed pixel budget.',
  resultTimeout: 'The editor took too long to return a tool result.',
  providerTimeout: 'Could not reach the model provider. Try again shortly.',
  providerUnavailable: 'Could not reach the model provider. Try again shortly.',
  providerIncomplete: 'The model hit its output token limit before finishing. Try lowering Reasoning effort in AI Settings or simplifying the prompt.',
  providerContextTooLarge: 'The draft context grew too large for the model. Try a simpler prompt.',
  stepLimit: 'The agent reached its edit limit. Try narrowing the requested animation.',
  plannerTimeout: 'The planner took too long. Try again.',
  draftChecklistIncomplete: 'The agent could not complete the draft checklist.',
  cliMissing: 'The agent app is not installed on this computer. Install it in AI Settings.',
  cliFailed: 'The agent app stopped with an error.',
  cliMcpFailed: 'The agent app could not connect to the editor tools. Restart the gateway and try again.',
  enhanceEmpty: 'The model returned no prompt. Try again.',
  tooManyEnhancements: 'Another prompt is being enhanced. Try again in a moment.',
};

/** The sentence for a gateway error code, followed by the provider's own words when it gave any. */
export function gatewayError(code: unknown, detail: unknown, fallback: string): string {
  const known = typeof code === 'string' ? code : '';
  const shown = known && /^[A-Za-z0-9_-]{1,64}$/.test(known) ? ` (${known})` : '';
  const text = Object.hasOwn(ERROR_TEXT, known) ? ERROR_TEXT[known] : `${fallback}${shown}.`;
  // The provider's own words, when it gave any, say what to change.
  const said = typeof detail === 'string' ? detail.replace(/\s+/g, ' ').trim().slice(0, 300) : '';
  return said ? `${text} ${said}` : text;
}

export async function runAgent({ url, prompt, tools, signal: cancel, execute, onAsk, onVariant, savedMotions = [], onPlan, onChecklist, onDelta, onUsage, onStage, deepseek, fetcher = fetch }: AgentRequest) {
  const gateway = new URL(url);
  if (deepseek && (gateway.protocol !== 'http:' || !['127.0.0.1', 'localhost'].includes(gateway.hostname)
    || gateway.username || gateway.password)) throw new Error('Live models require a local AI gateway.');
  // A hard brief takes many model turns; each turn has its own idle limit in the gateway.
  const signal = AbortSignal.any([cancel, AbortSignal.timeout(deepseek ? 1_800_000 + (onAsk ? MAX_QUESTIONS * ANSWER_TIMEOUT_MS : 0) : 120_000)]);
  const post = (path: string, body: string) => fetcher(new URL(path, url).href, {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body, signal, redirect: 'error',
  });
  let response: Response;
  const endpoint = deepseek?.local ? '/v1/agent/byok' : deepseek ? '/v1/agent/deepseek' : '/v1/agent/run';
  const provider = deepseek?.local ?? (deepseek ? 'deepseek' : 'mock');
  try {
    response = await post(endpoint, JSON.stringify({
      provider, prompt, allowedTools: tools,
      ...(deepseek && !deepseek.local && onChecklist && { draftChecklist: true }),
      ...(deepseek && onAsk && { askUser: true }),
      ...(deepseek && onAsk && onVariant && { variants: true }),
      ...(deepseek && savedMotions.length > 0 && { savedMotions }),
      ...(deepseek && {
        model: deepseek.model, ...(!deepseek.local && { apiKey: deepseek.apiKey }),
        ...(deepseek.local && deepseek.effort && { effort: deepseek.effort }),
        ...(deepseek.local && deepseek.qualityMode && { qualityMode: true }),
        references: deepseek.references.map(({ image, time, timing, format, kind, analysis }) => ({
          image, time, ...(timing && { timing }), ...(format && { format }), ...(kind && { kind }), ...(analysis && { analysis }),
        })),
        ...(deepseek.reasoningEffort !== undefined && { reasoningEffort: deepseek.reasoningEffort }),
        ...(deepseek.renderReview !== undefined && { renderReview: deepseek.renderReview }),
        ...(deepseek.history?.length && { history: deepseek.history }),
      }),
    }));
  } catch {
    signal.throwIfAborted();
    throw new Error(`Could not reach the local AI gateway. Start it and try again.${originMismatchHint()}`);
  }
  if (!response.ok || !response.body) {
    await response.body?.cancel();
    if (deepseek && response.status === 403) throw new Error('The local AI gateway rejected the request (403). Check VBIE_AI_ORIGIN and ensure VBIE_AI_LIVE_ENABLED is not set to 0.');
    throw new Error(`Gateway could not start the run (${response.status})`);
  }

  let runId: string | null = null;
  let pending: string | null = null;
  const seen = new Set<string>();
  const encoder = new TextEncoder();
  let uploaded = 0;
  for await (const event of lines(response.body, signal)) {
    signal.throwIfAborted();
    if (runId === null) {
      if (event.type !== 'plan' || typeof event.runId !== 'string' || !UUID.test(event.runId)
        || typeof event.text !== 'string' || event.text.length > 1024) invalid();
      runId = event.runId;
      onPlan?.(event.text);
      continue;
    }
    if (event.runId !== runId) invalid();
    if (event.type === 'error') {
      throw new Error(gatewayError(event.code, event.detail, 'The AI gateway could not complete the draft'));
    }
    if (event.type === 'done') {
      // A live model may answer without editing (a question, a refusal, a quota notice).
      if (pending !== null || (seen.size === 0 && !deepseek) || event.steps !== seen.size) invalid();
      return { stepLimitReached: event.stepLimitReached === true,
        ...(typeof event.reply === 'string' && { reply: event.reply.slice(0, 8000) }) };
    }
    if (event.type === 'delta') {
      if ((event.channel !== 'reasoning' && event.channel !== 'assistant') || typeof event.text !== 'string') invalid();
      onDelta?.(event.channel, event.text);
      continue;
    }
    if (event.type === 'checklist') {
      if (!isDraftChecklist(event.checklist)) invalid();
      onChecklist?.(event.checklist);
      continue;
    }
    if (event.type === 'stage') {
      if ((event.stage !== 'build' && event.stage !== 'review')
        || typeof event.model !== 'string' || event.model.length === 0 || event.model.length > 128
        || (event.effort !== undefined && (typeof event.effort !== 'string' || !/^[a-z]{1,12}$/.test(event.effort)))) {
        invalid();
      }
      onStage?.({
        stage: event.stage,
        model: event.model,
        ...(event.effort !== undefined ? { effort: event.effort } : {}),
      });
      continue;
    }
    if (event.type === 'usage') {
      if (typeof event.inputTokens === 'number' && typeof event.outputTokens === 'number') {
        onUsage?.({
          step: typeof event.step === 'number' ? event.step : 0,
          inputTokens: event.inputTokens,
          outputTokens: event.outputTokens,
          cachedTokens: typeof event.cachedTokens === 'number' ? event.cachedTokens : 0,
          elapsedMs: typeof event.elapsedMs === 'number' ? event.elapsedMs : 0,
        });
      }
      continue;
    }
    if (event.type === 'tool_result') {
      if (pending === null || event.callId !== pending) invalid();
      pending = null;
      continue;
    }
    const asks = Boolean(deepseek && onAsk) && event.name === ASK_USER;
    const starts = Boolean(deepseek && onAsk && onVariant) && event.name === START_VARIANT;
    const saved = Boolean(deepseek && savedMotions.length > 0) && event.name === APPLY_SAVED_MOTION;
    if (event.type !== 'tool_call' || pending !== null || seen.size === (deepseek ? DEEPSEEK_STEPS : STEPS)
      || typeof event.callId !== 'string' || !UUID.test(event.callId) || seen.has(event.callId)
      || typeof event.name !== 'string' || !(asks || starts || saved || tools.includes(event.name)) || !record(event.args)) invalid();
    checkRender(event.name, event.args);
    pending = event.callId;
    seen.add(pending);
    const result: AgentToolResult = asks
      ? { kind: 'json', value: { answer: await onAsk!(...askedQuestion(event.args)) } }
      : starts ? onVariant!(variantTitle(event.args)) : execute(event.name, event.args);
    signal.throwIfAborted();
    const payload = JSON.stringify({
      callId: pending, result: result.kind === 'png' ? { kind: 'png', base64: pngBase64(result.bytes) } : result,
    });
    if (payload.length > UPLOAD_BYTES) throw new Error('A tool result exceeds the 8 MiB gateway limit.');
    const size = encoder.encode(payload).byteLength;
    if (size > UPLOAD_BYTES) throw new Error('A tool result exceeds the 8 MiB gateway limit.');
    uploaded += size;
    if (uploaded > RUN_UPLOAD_BYTES) throw new Error('Tool results exceed the 32 MiB budget for this draft.');
    const uploadResult = async (): Promise<Response> => {
      try {
        return await post(`/v1/agent/runs/${runId}/results`, payload);
      } catch {
        signal.throwIfAborted();
        try {
          return await post(`/v1/agent/runs/${runId}/results`, payload);
        } catch {
          signal.throwIfAborted();
          throw new Error('Lost connection to the local AI gateway while sending a tool result.');
        }
      }
    };
    const upload = await uploadResult();
    if (upload.status !== 204) {
      await upload.body?.cancel();
      throw new Error(`Gateway rejected a tool result (${upload.status})`);
    }
  }
  throw new Error('The gateway disconnected before the draft was ready.');
}
