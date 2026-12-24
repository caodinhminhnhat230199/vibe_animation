/**
 * Prompt enhancement: the user's chosen model rewrites a draft request into a complete brief for the animation
 * agent, which the user reviews before sending. The model gets no editor tools for this.
 */
import { randomBytes } from 'node:crypto';
import { mkdtemp, rm } from 'node:fs/promises';
import type { IncomingMessage, ServerResponse } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { CliProvider } from './cli-agents.js';
import type { CliAgent } from './cli-planner.js';
import { body, HttpError, json, object } from './http.js';
import type { McpHandler } from './mcp.js';
import { postJson } from './providers.js';
import { CLI_PROVIDERS, EFFORT } from './setup.js';

export const ENHANCE_INSTRUCTIONS = [
  'You rewrite a request for the vbie animation agent into a clear, complete brief it can follow to build the best possible result.',
  'Keep the user\'s intent, names, language (write in the language of the request) and every explicit requirement; never drop or contradict anything.',
  'A request in Vietnamese, even typed without diacritics, gets a brief in Vietnamese with diacritics.',
  'Read informal or unaccented text (for example Vietnamese without diacritics) carefully and keep its meaning; where a word could mean two things, take the reading that fits an animation request, such as a pressed button sinking rather than spinning.',
  'Use the artboard size and layer names the context gives; never invent a size.',
  'Where the request leaves something open, make a concrete choice that serves it instead of asking. Cover, under short headings with bullets:',
  '1. Goal: what is made, where it is used, and the art style (flat vector, pixel art, hand-drawn ink, ...) when the request names or implies one.',
  '2. Elements: each visible element with a name, shape and style, colors as #RRGGBB, size and position on the artboard.',
  '3. Motion: per element what changes, from and to values, duration in seconds, easing (ease-out, spring, ...), delays or stagger, loop or one-shot.',
  '4. States and interactions, only when the request implies them: state names, inputs or triggers, transitions and their timing.',
  '5. References, when attached: import an SVG exactly; slice an illustrated character into parts with pivots on its joints; match its colors and proportions.',
  '6. Quality: smooth 60 fps motion, crisp edges, one consistent style, no overlaps or gaps at joints, few effects.',
  '7. Done when: two to four checks the result must pass.',
  'Stay under 250 words unless the request itself is longer. Output only the brief: no preamble, no notes, no code fences. Do not call tools.',
].join('\n');

const MAX_PROMPT = 8192;
const MAX_CONTEXT = 2000;
const MAX_BODY = 64 * 1024;
const TIMEOUT_MS = 180_000;
/** Enhancements running at once; each starts a CLI or calls a provider. */
const MAX_RUNNING = 2;

export interface EnhanceRequest {
  provider: 'deepseek' | CliProvider;
  model: string;
  effort?: string;
  apiKey?: string;
  prompt: string;
  context: string;
}

export function parseEnhance(input: unknown): EnhanceRequest | null {
  if (!object(input)) return null;
  const { provider, model = '', effort, apiKey, prompt, context = '' } = input;
  const local = CLI_PROVIDERS.includes(provider as CliProvider);
  if (!local && provider !== 'deepseek') return null;
  if (typeof prompt !== 'string' || !prompt.trim() || prompt.length > MAX_PROMPT) return null;
  if (typeof context !== 'string' || context.length > MAX_CONTEXT) return null;
  if (typeof model !== 'string' || !/^([A-Za-z0-9][A-Za-z0-9._:/[\]-]{0,127})?$/.test(model)) return null;
  if (effort !== undefined && (typeof effort !== 'string' || !EFFORT.test(effort))) return null;
  if (provider === 'deepseek') {
    if (typeof apiKey !== 'string' || !/^[!-~]{1,256}$/.test(apiKey)) return null;
    if (model !== 'deepseek-flash' && model !== 'deepseek-v4-pro') return null;
  } else if (apiKey !== undefined && apiKey !== '') {
    return null;
  }
  return { provider: provider as EnhanceRequest['provider'], model, ...(typeof effort === 'string' ? { effort } : {}),
    ...(provider === 'deepseek' ? { apiKey: apiKey as string } : {}), prompt, context };
}

function message(request: EnhanceRequest): string {
  return request.context ? `Context: ${request.context}\n\nRequest:\n${request.prompt}` : `Request:\n${request.prompt}`;
}

/** The brief without fences or quotes a model may wrap it in, within the run prompt limit. */
export function cleanBrief(text: string): string {
  const fenced = text.trim().match(/^```[a-z]*\n([\s\S]*?)\n```$/);
  return (fenced ? fenced[1]! : text).trim().slice(0, MAX_PROMPT);
}

export interface EnhanceDeps {
  cliAgent: (provider: CliProvider) => CliAgent;
  /** Registers an MCP endpoint with no tools (the CLIs expect one) and returns its URL and a release function. */
  emptyMcp: () => { url: string; release: () => void };
  fetcher?: typeof fetch;
}

export async function enhancePrompt(request: EnhanceRequest, deps: EnhanceDeps, signal: AbortSignal): Promise<string> {
  if (request.provider === 'deepseek') {
    const response = await postJson('https://api.deepseek.com/responses', { Authorization: `Bearer ${request.apiKey}` }, {
      model: request.model, instructions: ENHANCE_INSTRUCTIONS, max_output_tokens: 4096,
      input: [{ role: 'user', content: [{ type: 'input_text', text: message(request) }] }],
    }, signal, deps.fetcher ?? fetch);
    const output = Array.isArray(response.output) ? response.output : [];
    const text = output.filter(object).flatMap((item) => (Array.isArray(item.content) ? item.content : []))
      .filter(object).flatMap((part) => (typeof part.text === 'string' ? [part.text] : [])).join('');
    return cleanBrief(text);
  }
  const dir = await mkdtemp(join(tmpdir(), 'vbie-enhance-'));
  const mcp = deps.emptyMcp();
  let text = '';
  try {
    await deps.cliAgent(request.provider).run({
      mcpUrl: mcp.url, tools: [], instructions: ENHANCE_INSTRUCTIONS, prompt: message(request), cwd: dir, signal,
      ...(request.model ? { model: request.model } : {}), ...(request.effort ? { effort: request.effort } : {}),
      onDelta: ({ channel, text: said }) => { if (channel === 'assistant') text += said; },
      onUsage: () => {},
    });
  } finally {
    mcp.release();
    await rm(dir, { recursive: true, force: true, maxRetries: 3 }).catch(() => {});
  }
  return cleanBrief(text);
}

/** `POST /v1/agent/enhance` from the editor: `{ prompt }`, or an error code. */
export function enhanceRoute(deps: Omit<EnhanceDeps, 'emptyMcp'> & {
  mcpSessions: Map<string, McpHandler>;
  mcpUrl: (token: string) => string;
}) {
  let running = 0;
  return async (request: IncomingMessage, response: ServerResponse, trustedOrigin: boolean): Promise<boolean> => {
    if (request.method !== 'POST' || request.url !== '/v1/agent/enhance') return false;
    if (!trustedOrigin) throw new HttpError(403, 'originDenied');
    if (running >= MAX_RUNNING) throw new HttpError(429, 'tooManyEnhancements');
    running++;
    try {
      const { value } = await body(request, MAX_BODY);
      const parsed = parseEnhance(value);
      if (!parsed) throw new HttpError(400, 'badEnhance');
      const controller = new AbortController();
      response.on('close', () => { if (!response.writableEnded) controller.abort(); });
      const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(TIMEOUT_MS)]);
      const emptyMcp = () => {
        const token = randomBytes(24).toString('hex');
        deps.mcpSessions.set(token, { tools: [], call: async () => ({ content: [{ type: 'text', text: 'No tools here.' }], isError: true }) });
        return { url: deps.mcpUrl(token), release: () => deps.mcpSessions.delete(token) };
      };
      let prompt: string;
      try {
        prompt = await enhancePrompt(parsed, { ...deps, emptyMcp }, signal);
      } catch (error) {
        const code = error instanceof Error ? error.message : 'enhanceFailed';
        const detail = error instanceof Error && 'detail' in error && typeof error.detail === 'string' ? error.detail : undefined;
        json(response, 502, { error: code, ...(detail ? { detail } : {}) });
        return true;
      }
      if (!prompt) {
        json(response, 502, { error: 'enhanceEmpty' });
        return true;
      }
      json(response, 200, { prompt });
      return true;
    } finally {
      running--;
    }
  };
}
