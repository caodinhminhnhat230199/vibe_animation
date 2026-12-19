import { deepseekOptions, expansionAllowed, MAX_DEEPSEEK_BODY } from './deepseek.js';
import { parseByokOptions } from './provider-config.js';
import { randomUUID } from 'node:crypto';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import { BuiltInPlanner, type Exchange, type Planner } from './planner.js';
import { ProviderPlanner, type ProviderName, type ToolDefinition } from './providers.js';
import type { DraftChecklist } from './draft-checklist.js';
import { CORE_TOOL_DEFINITIONS } from './core-tools.generated.js';
import { minimumEffort } from './routing.js';

const MAX_RUN_BODY = 64 * 1024;
// Agent render proposals are capped at 1M pixels: RGBA PNG + base64 fits under 8 MiB.
const MAX_IMAGE_PIXELS = 1024 * 1024;
export const MAX_RESULT_BODY = 8 * 1024 * 1024;
export const MAX_RUN_RESULT_BYTES = 32 * 1024 * 1024;
const MAX_RUNS = 8;
const MAX_ADMISSIONS_PER_MINUTE = 60;
export const MAX_STEPS = 12;
export const DEEPSEEK_STEPS = 128;
const MAX_POLICY_DENIALS = 3;
const RESULT_TIMEOUT_MS = 30_000;
export const PLANNER_TIMEOUT_MS = 10_000;
export const DEEPSEEK_PLANNER_TIMEOUT_MS = 180_000;
/** A planner turn that keeps streaming may run this many timeouts in all (one turn can include a retry). */
export const PLANNER_TURN_LIMIT = 3;
const TOOLS = new Set<string>(CORE_TOOL_DEFINITIONS.map((tool) => tool.name));
const CORE_TOOLS = new Map<string, ToolDefinition>(
  CORE_TOOL_DEFINITIONS.map((tool) => [tool.name, tool]));

interface Pending { callId: string; resolve: (value: unknown) => void; reject: (error: Error) => void; timer: NodeJS.Timeout }
interface Run {
  id: string; response: ServerResponse; prompt: string; allowed: Set<string>;
  history: Exchange[]; dispatchedSteps: number; pending?: Pending; cancelled: boolean; resultBytes: number;
  controller: AbortController; provider: string; startedAt: number; outcome: 'done' | 'error' | 'cancelled';
  errorCode?: string; planSent?: boolean;
  /** When the provider last streamed anything for this run (ms). */
  activeAt?: number;
}

export interface RunLog { runId: string; provider: string; outcome: 'done' | 'error' | 'cancelled'; errorCode?: string; steps: number; durationMs: number }

class HttpError extends Error {
  constructor(readonly status: number, readonly code: string) { super(code); }
}

async function body(request: IncomingMessage, limit: number): Promise<{ value: unknown; bytes: number }> {
  return new Promise((resolve, reject) => {
    const chunks: Buffer[] = [];
    let size = 0;
    let stopped = false;
    request.on('data', (chunk: Buffer) => {
      if (stopped) return;
      size += chunk.length;
      if (size > limit) {
        stopped = true;
        chunks.length = 0;
        reject(new HttpError(413, 'requestTooLarge'));
        return;
      }
      chunks.push(chunk);
    });
    request.on('end', () => {
      if (stopped) return;
      try { resolve({ value: JSON.parse(Buffer.concat(chunks).toString('utf8')) as unknown, bytes: size }); }
      catch { reject(new HttpError(400, 'badJson')); }
    });
    request.on('error', reject);
    request.on('close', () => {
      if (!request.complete && !stopped) {
        stopped = true;
        reject(new HttpError(400, 'clientClosed'));
      }
    });
  });
}

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function liveProvider(value: unknown): value is ProviderName {
  return value === 'openai' || value === 'anthropic' || value === 'gemini';
}

function definitions(value: unknown, allowed: Set<string>): value is ToolDefinition[] {
  if (!Array.isArray(value) || value.length !== allowed.size) return false;
  const seen = new Set<string>();
  return value.every((item) => {
    if (!object(item) || typeof item.name !== 'string' || !allowed.has(item.name)
      || seen.has(item.name) || typeof item.description !== 'string'
      || !object(item.inputSchema) || item.inputSchema.type !== 'object') return false;
    seen.add(item.name);
    return JSON.stringify(item) === JSON.stringify(CORE_TOOLS.get(item.name));
  });
}

function json(response: ServerResponse, status: number, value: unknown): void {
  response.writeHead(status, { 'content-type': 'application/json; charset=utf-8' });
  response.end(JSON.stringify(value));
}

function event(run: Run, value: Record<string, unknown>): void {
  if (!run.cancelled && value.type === 'done') run.outcome = 'done';
  if (!run.cancelled && value.type === 'error') {
    run.outcome = 'error';
    run.errorCode = typeof value.code === 'string' ? value.code : 'internal';
  }
  if (!run.response.writableEnded) run.response.write(`${JSON.stringify(value)}\n`);
}

function resultEvent(value: unknown): unknown {
  if (object(value) && value.kind === 'png' && typeof value.base64 === 'string') {
    return { kind: 'png', base64Length: value.base64.length };
  }
  return value;
}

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

/**
 * Rejects with `plannerTimeout` once `idleMs` pass with no activity (`lastActive()` moves with every streamed
 * delta) or `idleMs * PLANNER_TURN_LIMIT` pass in all, so a long answer that is still streaming is not cut off.
 */
export function plannerDeadline(idleMs: number, lastActive: () => number | undefined, onTimeout: () => void):
  { promise: Promise<never>; clear: () => void } {
  const started = Date.now();
  let timer: NodeJS.Timeout | undefined;
  const promise = new Promise<never>((_resolve, reject) => {
    const check = () => {
      const now = Date.now();
      const idleLeft = Math.max(lastActive() ?? started, started) + idleMs - now;
      const left = Math.min(idleLeft, started + idleMs * PLANNER_TURN_LIMIT - now);
      if (left > 0) {
        timer = setTimeout(check, left);
        return;
      }
      reject(new Error('plannerTimeout'));
      onTimeout();
    };
    timer = setTimeout(check, idleMs);
  });
  return { promise, clear: () => clearTimeout(timer) };
}

async function nextWithDeadline(run: Run, planner: Planner, timeoutMs: number) {
  let onAbort: (() => void) | undefined;
  const deadline = plannerDeadline(timeoutMs, () => run.activeAt, () => run.controller.abort());
  try {
    const closed = new Promise<never>((_resolve, reject) => {
      onAbort = () => reject(new Error('clientClosed'));
      run.controller.signal.addEventListener('abort', onAbort, { once: true });
    });
    return await Promise.race([
      planner.next(run.prompt, run.history, run.controller.signal), deadline.promise, closed,
    ]);
  } finally {
    deadline.clear();
    if (onAbort) run.controller.signal.removeEventListener('abort', onAbort);
  }
}

function deepseekPolicyError(run: Run, proposal: { name: string; args: Record<string, unknown> }):
  { code: 'toolDenied' | 'imageBudget'; message: string } | null {
  if (!TOOLS.has(proposal.name) || !run.allowed.has(proposal.name)) {
    return {
      code: 'toolDenied',
      message: `Tool "${proposal.name}" is not available. Use only declared tools: ${[...run.allowed].join(', ')}.`,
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

async function execute(run: Run, planner: Planner, runs: Map<string, Run>, plannerTimeoutMs: number,
  stepLimit: number, logRun: (record: RunLog) => void): Promise<void> {
  try {
    let policyDenials = 0;
    event(run, { type: 'plan', runId: run.id, text: planner.describe(run.prompt) });
    run.planSent = true;
    for (let step = 0; step < stepLimit; step++) {
      if (run.cancelled) return;
      const proposal = await nextWithDeadline(run, planner, plannerTimeoutMs);
      if (run.cancelled) return;
      if (!proposal) {
        event(run, { type: 'done', runId: run.id, steps: run.dispatchedSteps });
        return;
      }
      if (run.provider === 'deepseek' && run.allowed.size > 0) {
        const policyError = deepseekPolicyError(run, proposal);
        if (policyError) {
          if (policyDenials >= MAX_POLICY_DENIALS) {
            event(run, { type: 'error', runId: run.id, code: policyError.code });
            return;
          }
          policyDenials++;
          run.history.push({ ...proposal, result: { kind: 'json', value: { error: policyError } } });
          continue;
        }
        policyDenials = 0;
      } else {
        if (!TOOLS.has(proposal.name) || !run.allowed.has(proposal.name)) {
          event(run, { type: 'error', runId: run.id, code: 'toolDenied' });
          return;
        }
        if (run.provider === 'deepseek' && proposal.name === 'apply_commands' && !expansionAllowed(proposal.args.commands)) {
          event(run, { type: 'error', runId: run.id, code: 'toolDenied' });
          return;
        }
        if (!imageAllowed(proposal.name, proposal.args)) {
          event(run, { type: 'error', runId: run.id, code: 'imageBudget' });
          return;
        }
      }
      const callId = randomUUID();
      run.dispatchedSteps++;
      const result = await new Promise<unknown>((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('resultTimeout')), RESULT_TIMEOUT_MS);
        run.pending = { callId, resolve, reject, timer };
        event(run, { type: 'tool_call', runId: run.id, callId, name: proposal.name, args: proposal.args });
      });
      run.history.push({ ...proposal, result });
      event(run, { type: 'tool_result', runId: run.id, callId, result: resultEvent(result) });
    }
    const hasChecklist = planner instanceof ProviderPlanner && planner.checklistPending();
    if ((run.provider === 'deepseek' || hasChecklist) && run.dispatchedSteps > 0) {
      const last = run.history.at(-1);
      const validated = last?.name === 'validate' && object(last.result) && last.result.kind === 'json'
        && object(last.result.value) && last.result.value.valid === true;
      if (validated && hasChecklist) {
        // Give the model a chance to review without dispatching another browser edit.
        try { await nextWithDeadline(run, planner, plannerTimeoutMs); }
        catch { /* Leave the validated draft open if the review cannot finish. */ }
        if (run.cancelled) return;
      }
      const complete = validated && (!hasChecklist || !planner.checklistPending());
      event(run, { type: 'done', runId: run.id, steps: run.dispatchedSteps, ...(complete ? {} : { stepLimitReached: true }) });
      return;
    }
    event(run, { type: 'error', runId: run.id, code: 'stepLimit' });
  } catch (error) {
    event(run, { type: 'error', runId: run.id, code: error instanceof Error ? error.message : 'internal' });
  } finally {
    if (run.pending) clearTimeout(run.pending.timer);
    runs.delete(run.id);
    run.response.end();
    try { logRun({ runId: run.id, provider: run.provider, outcome: run.outcome,
      ...(run.errorCode ? { errorCode: run.errorCode } : {}),
      steps: run.dispatchedSteps, durationMs: performance.now() - run.startedAt }); }
    catch { /* Logging must not interrupt the run. */ }
  }
}

export function createGateway(
  planner: Planner = new BuiltInPlanner(), options: {
    plannerTimeoutMs?: number; deepseekStepLimit?: number; providerFetch?: typeof fetch; providerEnv?: NodeJS.ProcessEnv;
    logRun?: (record: RunLog) => void;
  } = {},
): Server {
  const runs = new Map<string, Run>();
  const resultReaders = new Set<Pending>();
  let activeSlots = 0;
  let admissionWindow = Date.now();
  let admissions = 0;
  const logRun = options.logRun ?? ((record: RunLog) => console.info(JSON.stringify({ type: 'agent_run', ...record })));
  const plannerTimeoutMs = Math.min(PLANNER_TIMEOUT_MS, Math.max(1, options.plannerTimeoutMs ?? PLANNER_TIMEOUT_MS));
  const deepseekStepLimit = Math.min(DEEPSEEK_STEPS, Math.max(1, Math.floor(options.deepseekStepLimit ?? DEEPSEEK_STEPS)));
  const server = createServer({ connectionsCheckingInterval: 1000 }, async (request, response) => {
    const origin = request.headers.origin;
    const allowedOrigin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
    if (origin === allowedOrigin) {
      response.setHeader('access-control-allow-origin', origin);
      response.setHeader('vary', 'Origin');
      response.setHeader('access-control-allow-methods', 'GET, POST, OPTIONS');
      response.setHeader('access-control-allow-headers', 'content-type');
    }
    if (request.method === 'OPTIONS') { response.writeHead(204); response.end(); return; }
    if (request.method === 'GET' && request.url === '/health') { json(response, 200, { ok: true }); return; }
    if (request.method === 'GET' && request.url === '/v1/agent/status') {
      const env = options.providerEnv ?? process.env;
      json(response, 200, {
        ok: true,
        deepseekEnabled: env.VBIE_AI_LIVE_ENABLED !== '0',
        byokEnabled: env.VBIE_AI_LIVE_ENABLED !== '0',
        byokProviders: ['deepseek', 'openai', 'anthropic', 'gemini', 'openai-compatible'],
        serverLiveEnabled: env.VBIE_AI_LIVE_ENABLED === '1',
      });
      return;
    }
    let reserved = false;
    let created: Run | undefined;
    try {
      if (request.method === 'POST') {
        if (origin !== undefined && origin !== allowedOrigin) throw new HttpError(403, 'originDenied');
        const mediaType = request.headers['content-type']?.split(';', 1)[0]?.trim().toLowerCase();
        if (mediaType !== 'application/json') throw new HttpError(415, 'jsonRequired');
      }
      const deepseek = request.url === '/v1/agent/deepseek';
      const byok = request.url === '/v1/agent/byok';
      if (request.method === 'POST' && (request.url === '/v1/agent/run' || deepseek || byok)) {
        const env = options.providerEnv ?? process.env;
        const reviewLimit = env.VBIE_AI_DRAFT_REVIEW_LIMIT ? Number(env.VBIE_AI_DRAFT_REVIEW_LIMIT) : undefined;
        if ((deepseek || byok) && (origin !== allowedOrigin || !/^https?:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(origin))) {
          throw new HttpError(403, 'originDenied');
        }
        if ((deepseek || byok) && env.VBIE_AI_LIVE_ENABLED === '0') throw new HttpError(403, 'liveDisabled');
        const now = Date.now();
        if (now < admissionWindow || now - admissionWindow >= 60_000) {
          admissionWindow = now;
          admissions = 0;
        }
        if (admissions >= MAX_ADMISSIONS_PER_MINUTE) throw new HttpError(429, 'rateLimited');
        admissions++;
        if (activeSlots >= MAX_RUNS) throw new HttpError(429, 'tooManyRuns');
        activeSlots++;
        reserved = true;
        const { value: input } = await body(request, (deepseek || byok) ? MAX_DEEPSEEK_BODY : MAX_RUN_BODY);
        if (!object(input) || typeof input.prompt !== 'string' || !input.prompt.trim() || input.prompt.length > 8192
          || (!byok && input.provider !== 'mock' && input.provider !== 'deepseek' && !liveProvider(input.provider))
          || (!byok && deepseek !== (input.provider === 'deepseek'))
          || (input.allowedTools !== undefined &&
            (!Array.isArray(input.allowedTools) || input.allowedTools.length > TOOLS.size ||
              !input.allowedTools.every((name) => typeof name === 'string' && TOOLS.has(name))))) {
          throw new HttpError(400, 'badRun');
        }
        const allowed = new Set<string>((input.allowedTools as string[] | undefined) ?? TOOLS);
        const byokSettings = byok ? parseByokOptions(input) : null;
        if (byok && !byokSettings) throw new HttpError(400, 'badByokSettings');
        const providerName = byokSettings ? byokSettings.provider : String(input.provider);
        const run: Run = { id: randomUUID(), response, prompt: input.prompt,
          allowed, history: [], dispatchedSteps: 0, cancelled: false,
          resultBytes: 0, controller: new AbortController(), provider: providerName,
          startedAt: performance.now(), outcome: 'cancelled' };
        const emitDelta = (delta: { channel: 'reasoning' | 'assistant'; text: string }) => {
          run.activeAt = Date.now();
          if (run.cancelled || !run.planSent || !delta.text) return;
          event(run, { type: 'delta', runId: run.id, channel: delta.channel, text: delta.text.slice(0, 4096) });
        };
        const emitUsage = (usage: { inputTokens: number; outputTokens: number; cachedTokens: number; elapsedMs: number }) => {
          if (run.cancelled || !run.planSent) return;
          event(run, { type: 'usage', runId: run.id, step: run.dispatchedSteps, ...usage });
        };
        const onChecklist = input.draftChecklist === true ? (checklist: DraftChecklist) => {
          if (!run.cancelled) event(run, { type: 'checklist', runId: run.id, checklist });
        } : undefined;
        let runPlanner = planner;
        if (byokSettings) {
          const adapter = byokSettings.provider === 'openai-compatible' ? 'openai' : byokSettings.provider;
          runPlanner = new ProviderPlanner(adapter, [...allowed].flatMap((name) => CORE_TOOLS.get(name) ?? []), {
            key: byokSettings.key,
            model: byokSettings.model,
            baseUrl: byokSettings.baseUrl,
            references: byokSettings.references,
            reasoningEffort: minimumEffort(byokSettings.reasoningEffort, { prompt: input.prompt, references: byokSettings.references.length }),
            renderReview: byokSettings.renderReview,
            reviewLimit,
            history: byokSettings.history,
            stepLimit: deepseekStepLimit,
            fetcher: options.providerFetch,
            stream: options.providerFetch === undefined,
            onDelta: emitDelta,
            onUsage: emitUsage,
            onChecklist,
          });
        } else if (deepseek) {
          const settings = deepseekOptions(input);
          if (!settings) throw new HttpError(400, 'badDeepSeekSettings');
          const envEffort = env.VBIE_DEEPSEEK_REASONING_EFFORT;
          const fallbackEffort = envEffort === 'low' || envEffort === 'high' || envEffort === 'max' ? envEffort : undefined;
          const reasoningEffort = minimumEffort(settings.reasoningEffort ?? fallbackEffort,
            { prompt: input.prompt, references: settings.references.length });
          runPlanner = new ProviderPlanner('deepseek', [...allowed].flatMap((name) => CORE_TOOLS.get(name) ?? []),
            { ...settings, reviewLimit,
              stepLimit: deepseekStepLimit, reasoningEffort, fetcher: options.providerFetch,
              stream: options.providerFetch === undefined, onDelta: emitDelta, onUsage: emitUsage, onChecklist });
        } else if (liveProvider(input.provider)) {
          if (env.VBIE_AI_LIVE_ENABLED !== '1') throw new HttpError(403, 'liveDisabled');
          if (!definitions(input.toolDefinitions, allowed)) throw new HttpError(400, 'badToolDefinitions');
          const config = {
            openai: [env.OPENAI_API_KEY, env.VBIE_OPENAI_MODEL],
            anthropic: [env.ANTHROPIC_API_KEY, env.VBIE_ANTHROPIC_MODEL],
            gemini: [env.GEMINI_API_KEY, env.VBIE_GEMINI_MODEL],
          }[input.provider];
          const [key, model] = config;
          if (!key || !model) throw new HttpError(503, 'providerNotConfigured');
          runPlanner = new ProviderPlanner(input.provider,
            [...allowed].flatMap((name) => CORE_TOOLS.get(name) ?? []),
            { key, model, renderReview: env.VBIE_AI_RENDER_REVIEW === '1',
              reviewLimit, fetcher: options.providerFetch,
              stream: options.providerFetch === undefined, onDelta: emitDelta, onUsage: emitUsage, onChecklist });
        }
        created = run;
        runs.set(run.id, run);
        response.writeHead(200, { 'content-type': 'application/x-ndjson; charset=utf-8', 'cache-control': 'no-store' });
        response.on('close', () => {
          if (!response.writableEnded) {
            run.cancelled = true;
            run.outcome = 'cancelled';
            run.controller.abort();
            run.pending?.reject(new Error('clientClosed'));
            runs.delete(run.id);
          }
        });
        void execute(run, runPlanner, runs,
          (deepseek || byok) && options.plannerTimeoutMs === undefined ? DEEPSEEK_PLANNER_TIMEOUT_MS : plannerTimeoutMs,
          (deepseek || byok) ? deepseekStepLimit : MAX_STEPS, logRun).finally(() => { activeSlots--; });
        reserved = false;
        return;
      }
      const match = request.method === 'POST' && request.url?.match(/^\/v1\/agent\/runs\/([0-9a-f-]+)\/results$/);
      if (match) {
        const run = runs.get(match[1] ?? '');
        if (!run) throw new HttpError(404, 'runNotFound');
        const pending = run.pending;
        if (!pending) throw new HttpError(409, 'callMismatch');
        if (resultReaders.has(pending)) throw new HttpError(409, 'resultInFlight');
        if (resultReaders.size >= MAX_RUNS) throw new HttpError(429, 'tooManyResultUploads');
        resultReaders.add(pending);
        const stillPending = () => runs.get(run.id) === run && run.pending === pending && !run.cancelled;
        try {
          const { value: input, bytes } = await body(request, MAX_RESULT_BODY);
          if (!object(input) || typeof input.callId !== 'string' || !('result' in input)) {
            throw new HttpError(400, 'badResult');
          }
          if (!stillPending() || pending.callId !== input.callId) throw new HttpError(409, 'callMismatch');
          if (run.resultBytes + bytes > MAX_RUN_RESULT_BYTES) {
            pending.reject(new Error('resultBudgetExceeded'));
            throw new HttpError(413, 'resultBudgetExceeded');
          }
          run.pending = undefined;
          clearTimeout(pending.timer);
          run.resultBytes += bytes;
          pending.resolve(input.result);
          response.writeHead(204, { connection: 'close' });
          response.end();
        } catch (error) {
          if (error instanceof HttpError && error.code === 'requestTooLarge' && stillPending()) {
            pending.reject(new Error('resultTooLarge'));
          }
          throw error;
        } finally {
          resultReaders.delete(pending);
        }
        return;
      }
      throw new HttpError(404, 'notFound');
    } catch (error) {
      if (reserved) {
        activeSlots--;
        if (created) runs.delete(created.id);
      }
      const failure = error instanceof HttpError ? error : new HttpError(500, 'internal');
      if (!response.destroyed) json(response, failure.status, { error: failure.code });
    }
  });
  server.requestTimeout = 10_000;
  server.headersTimeout = 10_000;
  return server;
}
