import type { AgentModel } from './agent-reference';

export type ReasoningEffort = 'none' | 'low' | 'high' | 'max';

export interface AgentSettings {
  model: AgentModel;
  apiKey: string;
  reasoningEffort: ReasoningEffort;
  renderReview: boolean;
  autoApply: boolean;
  gatewayUrl: string;
  /** The 9Router model ID (for example `cc/claude-sonnet-4-5`). */
  routerModel?: string;
  /** 9Router's OpenAI-compatible base URL; the gateway uses http://localhost:20128/v1 without one. */
  routerBaseUrl?: string;
  /** Needed only when the 9Router dashboard requires an API key. */
  routerKey?: string;
}

export const MODEL_LABELS: Record<AgentModel, string> = {
  mock: 'Offline demo',
  'deepseek-flash': 'DeepSeek Flash',
  'deepseek-v4-pro': 'DeepSeek V4 Pro',
  '9router': '9Router',
};

export const NINEROUTER_BASE_URL = 'http://localhost:20128/v1';

export function formatUsageTelemetry(
  model: AgentModel,
  usage: { inputTokens: number; outputTokens: number; cachedTokens: number; elapsedMs: number },
): string {
  const fmt = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));
  const rates: Record<AgentModel, [number, number]> = {
    mock: [0, 0],
    'deepseek-flash': [0.14, 0.28],
    'deepseek-v4-pro': [0.55, 2.19],
    '9router': [0, 0], // depends on the routed model and account
  };
  const [inRate, outRate] = rates[model] ?? [0, 0];
  const uncached = Math.max(0, usage.inputTokens - usage.cachedTokens);
  const cost = ((uncached * inRate + usage.cachedTokens * inRate * 0.25 + usage.outputTokens * outRate) / 1_000_000);
  const sec = `${(usage.elapsedMs / 1000).toFixed(1)}s`;
  const cached = usage.cachedTokens > 0 ? ` (${fmt(usage.cachedTokens)} cached)` : '';
  const costStr = cost > 0 ? ` · ~$${cost < 0.01 ? cost.toFixed(4) : cost.toFixed(3)}` : '';
  return `${sec} · ${fmt(usage.inputTokens)} in${cached} / ${fmt(usage.outputTokens)} out${costStr}`;
}

export type GatewayCheckState = 'idle' | 'checking' | 'online' | 'disabled' | 'offline' | 'invalid';

export interface GatewayCheck {
  state: GatewayCheckState;
  message: string;
}

export const KEY_STORAGE = 'vbie.deepseek.key';
export const MODEL_STORAGE = 'vbie.ai.model';
export const REASONING_STORAGE = 'vbie.ai.reasoning-effort';
export const RENDER_REVIEW_STORAGE = 'vbie.ai.render-review';
export const AUTO_STORAGE = 'vbie.ai.auto-reference';
export const GATEWAY_STORAGE = 'vbie.ai.gateway-url';
export const ROUTER_MODEL_STORAGE = 'vbie.ai.9router-model';
export const ROUTER_BASE_URL_STORAGE = 'vbie.ai.9router-base-url';
export const ROUTER_KEY_STORAGE = 'vbie.ai.9router-key';

export const DEFAULT_GATEWAY_URL = import.meta.env.VITE_VBIE_AGENT_URL ?? 'http://127.0.0.1:8787';

const REASONING_VALUES = new Set<ReasoningEffort>(['none', 'low', 'high', 'max']);

function readStorage(key: string): string {
  try {
    return localStorage.getItem(key) ?? '';
  } catch {
    return '';
  }
}

function writeStorage(key: string, value: string): void {
  if (value) localStorage.setItem(key, value);
  else localStorage.removeItem(key);
}

/** Validates that a gateway URL targets a loopback HTTP origin without credentials or path suffixes. */
export function validateLocalGatewayUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }
  if (parsed.protocol !== 'http:' || parsed.username || parsed.password) return null;
  if (parsed.hostname !== '127.0.0.1' && parsed.hostname !== 'localhost') return null;
  if (parsed.pathname !== '/' || parsed.search || parsed.hash) return null;
  return parsed.origin;
}

const VALID_MODELS = new Set<AgentModel>([
  'mock', 'deepseek-flash', 'deepseek-v4-pro', '9router',
]);

/** Loads persisted AI Agent settings for this browser profile. */
export function loadAgentSettings(): AgentSettings {
  const savedModel = readStorage(MODEL_STORAGE) as AgentModel;
  const model: AgentModel = VALID_MODELS.has(savedModel) ? savedModel : 'mock';
  const savedEffort = readStorage(REASONING_STORAGE) as ReasoningEffort;
  const reasoningEffort: ReasoningEffort = REASONING_VALUES.has(savedEffort) ? savedEffort : 'none';
  const renderReview = readStorage(RENDER_REVIEW_STORAGE) !== 'off';
  const autoApply = readStorage(AUTO_STORAGE) !== 'off';
  const gatewayUrl = validateLocalGatewayUrl(readStorage(GATEWAY_STORAGE)) ?? DEFAULT_GATEWAY_URL;
  const routerModel = readStorage(ROUTER_MODEL_STORAGE) || undefined;
  const routerBaseUrl = readStorage(ROUTER_BASE_URL_STORAGE) || undefined;
  const routerKey = readStorage(ROUTER_KEY_STORAGE) || undefined;
  return {
    model,
    apiKey: readStorage(KEY_STORAGE),
    reasoningEffort,
    renderReview,
    autoApply,
    gatewayUrl,
    ...(routerModel ? { routerModel } : {}),
    ...(routerBaseUrl ? { routerBaseUrl } : {}),
    ...(routerKey ? { routerKey } : {}),
  };
}

/** Saves one 9Router setting (model ID, base URL or key), trimmed; empty removes it. */
export function saveRouterSetting(field: 'routerModel' | 'routerBaseUrl' | 'routerKey', value: string): string {
  const trimmed = value.trim();
  writeStorage({ routerModel: ROUTER_MODEL_STORAGE, routerBaseUrl: ROUTER_BASE_URL_STORAGE, routerKey: ROUTER_KEY_STORAGE }[field], trimmed);
  return trimmed;
}

export function saveApiKey(value: string): string {
  const trimmed = value.trim();
  writeStorage(KEY_STORAGE, trimmed);
  return trimmed;
}

export function saveModel(value: AgentModel): void {
  writeStorage(MODEL_STORAGE, value);
}

export function saveReasoningEffort(value: ReasoningEffort): void {
  writeStorage(REASONING_STORAGE, value === 'none' ? '' : value);
}

export function saveRenderReview(value: boolean): void {
  writeStorage(RENDER_REVIEW_STORAGE, value ? '' : 'off');
}

export function saveAutoApply(value: boolean): void {
  writeStorage(AUTO_STORAGE, value ? 'on' : 'off');
}

export function saveGatewayUrl(value: string): string {
  const normalized = validateLocalGatewayUrl(value);
  if (!normalized) throw new Error('Use a local http://127.0.0.1:<port> or http://localhost:<port> URL.');
  writeStorage(GATEWAY_STORAGE, normalized === DEFAULT_GATEWAY_URL ? '' : normalized);
  return normalized;
}

/** Resets tunable AI preferences to defaults while keeping the saved keys and 9Router model. */
export function resetAgentPreferences(currentApiKey: string): AgentSettings {
  const trimmedKey = currentApiKey.trim();
  const nextModel: AgentModel = trimmedKey ? 'deepseek-flash' : 'mock';
  saveModel(nextModel);
  saveReasoningEffort('none');
  saveRenderReview(true);
  saveAutoApply(true);
  writeStorage(GATEWAY_STORAGE, '');
  writeStorage(ROUTER_BASE_URL_STORAGE, '');
  const routerModel = readStorage(ROUTER_MODEL_STORAGE) || undefined;
  const routerKey = readStorage(ROUTER_KEY_STORAGE) || undefined;
  return {
    model: nextModel,
    apiKey: trimmedKey,
    reasoningEffort: 'none',
    renderReview: true,
    autoApply: true,
    gatewayUrl: DEFAULT_GATEWAY_URL,
    ...(routerModel ? { routerModel } : {}),
    ...(routerKey ? { routerKey } : {}),
  };
}

export function originMismatchHint(): string {
  if (typeof window === 'undefined') return '';
  const origin = window.location?.origin;
  if (!origin || !/^https?:\/\//.test(origin) || origin === 'http://localhost:5173') return '';
  return ` This tab is on ${origin}; make sure the gateway allows VBIE_AI_ORIGIN=${origin} (or restart with pnpm dev:ai).`;
}

/** Probes the configured loopback gateway's status endpoint for BYOK availability. */
export async function checkGatewayStatus(
  url: string,
  fetcher: typeof fetch = fetch,
  signal?: AbortSignal,
): Promise<GatewayCheck> {
  const origin = validateLocalGatewayUrl(url);
  if (!origin) {
    return { state: 'invalid', message: 'Use a local http://127.0.0.1:<port> or http://localhost:<port> URL.' };
  }
  try {
    const statusRes = await fetcher(`${origin}/v1/agent/status`, { method: 'GET', signal, redirect: 'error' });
    if (statusRes.ok) {
      const payload = (await statusRes.json()) as { ok?: unknown; deepseekEnabled?: unknown };
      if (payload?.ok === true) {
        return payload.deepseekEnabled === false
          ? { state: 'disabled', message: 'Gateway is online, but DeepSeek is disabled (VBIE_AI_LIVE_ENABLED=0).' }
          : { state: 'online', message: 'Gateway is online and ready for your DeepSeek API key.' };
      }
    }
    if (statusRes.status === 404) {
      const healthRes = await fetcher(`${origin}/health`, { method: 'GET', signal, redirect: 'error' });
      if (healthRes.ok) {
        return { state: 'online', message: 'Gateway is online (legacy /health endpoint).' };
      }
    }
    return { state: 'offline', message: `Gateway responded with HTTP ${statusRes.status}.` };
  } catch (error) {
    if (signal?.aborted) throw error;
    return { state: 'offline', message: `Gateway is offline. Start it with pnpm dev:ai.${originMismatchHint()}` };
  }
}

const ROUTER_ERRORS: Record<string, string> = {
  routerUnavailable: '9Router is not reachable. Start it with 9router, or check its URL.',
  routerHttp401: '9Router asked for an API key.',
  routerHttp403: '9Router refused the API key.',
  badRouterSettings: 'Check the 9Router URL and key.',
  liveDisabled: 'Live models are disabled on the gateway (VBIE_AI_LIVE_ENABLED=0).',
};

/** Asks the local gateway for the model IDs the user's 9Router offers. */
export async function fetchRouterModels(
  settings: Pick<AgentSettings, 'gatewayUrl' | 'routerBaseUrl' | 'routerKey'>,
  fetcher: typeof fetch = fetch,
  signal?: AbortSignal,
): Promise<string[]> {
  const origin = validateLocalGatewayUrl(settings.gatewayUrl);
  if (!origin) throw new Error('Use a local http://127.0.0.1:<port> or http://localhost:<port> gateway URL.');
  let response: Response;
  try {
    response = await fetcher(`${origin}/v1/agent/9router/models`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, signal, redirect: 'error',
      body: JSON.stringify({
        ...(settings.routerBaseUrl?.trim() ? { baseUrl: settings.routerBaseUrl.trim() } : {}),
        ...(settings.routerKey?.trim() ? { apiKey: settings.routerKey.trim() } : {}),
      }),
    });
  } catch (error) {
    if (signal?.aborted) throw error;
    throw new Error(`The local gateway is offline. Start it with pnpm dev:ai.${originMismatchHint()}`);
  }
  const payload = (await response.json().catch(() => null)) as { models?: unknown; error?: unknown } | null;
  if (response.ok && Array.isArray(payload?.models)) {
    return payload.models.filter((id): id is string => typeof id === 'string');
  }
  const code = typeof payload?.error === 'string' ? payload.error : '';
  throw new Error(ROUTER_ERRORS[code] ?? (response.status === 404
    ? 'Restart the local gateway to load 9Router models.'
    : `Could not load 9Router models (${code || `HTTP ${response.status}`}).`));
}
