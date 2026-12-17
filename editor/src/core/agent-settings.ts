import type { AgentModel } from './agent-reference';

export type ReasoningEffort = 'none' | 'low' | 'high' | 'max';

export interface AgentSettings {
  model: AgentModel;
  apiKey: string;
  reasoningEffort: ReasoningEffort;
  renderReview: boolean;
  autoApply: boolean;
  gatewayUrl: string;
  customModel?: string;
  customBaseUrl?: string;
}

export const MODEL_LABELS: Record<AgentModel, string> = {
  mock: 'Offline demo',
  'deepseek-flash': 'DeepSeek Flash',
  'deepseek-v4-pro': 'DeepSeek V4 Pro',
  openai: 'OpenAI (BYOK)',
  anthropic: 'Anthropic Claude (BYOK)',
  gemini: 'Google Gemini (BYOK)',
  'openai-compatible': 'Custom OpenAI-compatible',
};

export const DEFAULT_BYOK_MODELS: Partial<Record<AgentModel, string>> = {
  openai: 'gpt-4.1',
  anthropic: 'claude-sonnet-4-20250514',
  gemini: 'gemini-2.5-pro',
  'openai-compatible': 'gpt-4.1-mini',
};

export function isByokMultiProvider(model: AgentModel): model is 'openai' | 'anthropic' | 'gemini' | 'openai-compatible' {
  return model === 'openai' || model === 'anthropic' || model === 'gemini' || model === 'openai-compatible';
}

export function formatUsageTelemetry(
  model: AgentModel,
  usage: { inputTokens: number; outputTokens: number; cachedTokens: number; elapsedMs: number },
): string {
  const fmt = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));
  const rates: Record<AgentModel, [number, number]> = {
    mock: [0, 0],
    'deepseek-flash': [0.14, 0.28],
    'deepseek-v4-pro': [0.55, 2.19],
    openai: [2.0, 8.0],
    anthropic: [3.0, 15.0],
    gemini: [1.25, 10.0],
    'openai-compatible': [1.0, 4.0],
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
export const CUSTOM_MODEL_STORAGE = 'vbie.ai.custom-model';
export const CUSTOM_BASE_URL_STORAGE = 'vbie.ai.custom-base-url';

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
  'mock', 'deepseek-flash', 'deepseek-v4-pro', 'openai', 'anthropic', 'gemini', 'openai-compatible',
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
  const customModel = readStorage(CUSTOM_MODEL_STORAGE) || undefined;
  const customBaseUrl = readStorage(CUSTOM_BASE_URL_STORAGE) || undefined;
  return {
    model,
    apiKey: readStorage(KEY_STORAGE),
    reasoningEffort,
    renderReview,
    autoApply,
    gatewayUrl,
    ...(customModel ? { customModel } : {}),
    ...(customBaseUrl ? { customBaseUrl } : {}),
  };
}

export function saveCustomModel(value: string): string {
  const trimmed = value.trim();
  writeStorage(CUSTOM_MODEL_STORAGE, trimmed);
  return trimmed;
}

export function saveCustomBaseUrl(value: string): string {
  const trimmed = value.trim();
  writeStorage(CUSTOM_BASE_URL_STORAGE, trimmed);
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

/** Resets tunable AI preferences to defaults while preserving the user's saved API key. */
export function resetAgentPreferences(currentApiKey: string): AgentSettings {
  const trimmedKey = currentApiKey.trim();
  const nextModel: AgentModel = trimmedKey ? 'deepseek-flash' : 'mock';
  saveModel(nextModel);
  saveReasoningEffort('none');
  saveRenderReview(true);
  saveAutoApply(true);
  writeStorage(GATEWAY_STORAGE, '');
  writeStorage(CUSTOM_MODEL_STORAGE, '');
  writeStorage(CUSTOM_BASE_URL_STORAGE, '');
  return {
    model: nextModel,
    apiKey: trimmedKey,
    reasoningEffort: 'none',
    renderReview: true,
    autoApply: true,
    gatewayUrl: DEFAULT_GATEWAY_URL,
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
