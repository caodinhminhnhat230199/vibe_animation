import { NINEROUTER_BASE_URL } from './chat-completions.js';
import { deepseekOptions, validReferenceFrames, type ChatHistoryItem, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
import type { ProviderName } from './providers.js';

export type ByokProvider = ProviderName;

const BYOK_PROVIDERS = new Set<ByokProvider>(['deepseek', '9router']);
const REASONING_EFFORTS = new Set<DeepSeekReasoningEffort>(['none', 'low', 'high', 'max']);

export interface ByokOptions {
  provider: ByokProvider;
  key: string;
  model: string;
  baseUrl?: string;
  references: ReferenceFrame[];
  reasoningEffort?: DeepSeekReasoningEffort;
  renderReview?: boolean;
  history?: ChatHistoryItem[];
}

function isPrivateOrMetadataHost(hostname: string): boolean {
  const host = hostname.toLowerCase().replace(/^\[|\]$/g, '');
  if (host === 'localhost' || host === '127.0.0.1') return false;
  if (host === '0.0.0.0' || host === '::' || host === '::1' || host.endsWith('.local') || host.endsWith('.internal')) {
    return true;
  }
  const ipv4 = host.match(/^(\d+)\.(\d+)\.(\d+)\.(\d+)$/);
  if (ipv4) {
    const a = Number(ipv4[1]);
    const b = Number(ipv4[2]);
    if (a === 10 || a === 127 || a === 0) return true;
    if (a === 169 && b === 254) return true; // cloud metadata / link-local
    if (a === 172 && b >= 16 && b <= 31) return true;
    if (a === 192 && b === 168) return true;
    if (a === 100 && b >= 64 && b <= 127) return true; // CGNAT
  }
  if (/^(fc|fd|fe8|fe9|fea|feb)/i.test(host)) return true;
  return false;
}

/** Validates the 9Router base URL against SSRF and unsafe schemes (plain http only on loopback). */
export function validateCustomBaseUrl(raw: unknown): string | null {
  if (typeof raw !== 'string') return null;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 512) return null;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }
  if (parsed.username || parsed.password || parsed.search || parsed.hash) return null;
  const isLoopback = parsed.hostname === 'localhost' || parsed.hostname === '127.0.0.1';
  if (parsed.protocol === 'http:' && !isLoopback) return null;
  if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return null;
  if (!isLoopback && isPrivateOrMetadataHost(parsed.hostname)) return null;
  return parsed.href.replace(/\/+$/, '');
}

export function parseByokOptions(input: Record<string, unknown>): ByokOptions | null {
  const { provider, apiKey, model, baseUrl, references = [], reasoningEffort, renderReview, history } = input;
  if (typeof provider !== 'string' || !BYOK_PROVIDERS.has(provider as ByokProvider)) return null;
  // A local 9Router needs no key unless its dashboard requires one.
  const keyPattern = provider === '9router' ? /^[!-~]{0,256}$/ : /^[!-~]{1,256}$/;
  if (typeof apiKey !== 'string' || !keyPattern.test(apiKey)) return null;
  if (typeof model !== 'string' || !/^[A-Za-z0-9._:/-]{1,128}$/.test(model.trim())) return null;
  let normalizedBaseUrl: string | undefined;
  if (provider === '9router') {
    const valid = validateCustomBaseUrl(baseUrl === undefined || baseUrl === '' ? NINEROUTER_BASE_URL : baseUrl);
    if (!valid) return null;
    normalizedBaseUrl = valid;
  } else if (baseUrl !== undefined && baseUrl !== '') {
    return null;
  }
  if (provider === 'deepseek') {
    const settings = deepseekOptions({ ...input, model: model.trim() });
    return settings ? { provider, ...settings } : null;
  }
  if (!validReferenceFrames(references)) return null;
  if (reasoningEffort !== undefined
    && (typeof reasoningEffort !== 'string' || !REASONING_EFFORTS.has(reasoningEffort as DeepSeekReasoningEffort))) {
    return null;
  }
  if (renderReview !== undefined && typeof renderReview !== 'boolean') return null;
  if (history !== undefined && (!Array.isArray(history) || history.length > 12 || !history.every((item) =>
    item && typeof item === 'object'
    && ('role' in item) && (item.role === 'user' || item.role === 'assistant')
    && ('text' in item) && typeof item.text === 'string' && item.text.trim().length > 0 && item.text.length <= 1024))) {
    return null;
  }
  return {
    provider: provider as ByokProvider,
    key: apiKey,
    model: model.trim(),
    ...(normalizedBaseUrl ? { baseUrl: normalizedBaseUrl } : {}),
    references,
    reasoningEffort: reasoningEffort as DeepSeekReasoningEffort | undefined,
    renderReview: renderReview as boolean | undefined,
    history: history as ChatHistoryItem[] | undefined,
  };
}
