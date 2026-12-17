import type { ChatHistoryItem, DeepSeekReasoningEffort, ReferenceFrame } from './deepseek.js';

export type ByokProvider = 'deepseek' | 'openai' | 'anthropic' | 'gemini' | 'openai-compatible';

const BYOK_PROVIDERS = new Set<ByokProvider>(['deepseek', 'openai', 'anthropic', 'gemini', 'openai-compatible']);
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

/** Validates a custom OpenAI-compatible base URL against SSRF and unsafe schemes. */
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
  if (typeof apiKey !== 'string' || !/^[!-~]{1,256}$/.test(apiKey)) return null;
  if (typeof model !== 'string' || !/^[A-Za-z0-9._:/-]{1,128}$/.test(model.trim())) return null;
  let normalizedBaseUrl: string | undefined;
  if (provider === 'openai-compatible') {
    const valid = validateCustomBaseUrl(baseUrl);
    if (!valid) return null;
    normalizedBaseUrl = valid;
  } else if (baseUrl !== undefined && baseUrl !== '') {
    return null;
  }
  if (!Array.isArray(references) || references.length > 5) return null;
  if (!references.every((frame: unknown) => {
    if (!frame || typeof frame !== 'object' || !('image' in frame) || typeof frame.image !== 'string'
      || frame.image.length > 180_000 || !frame.image.startsWith('data:image/jpeg;base64,/9j/')
      || !/^[A-Za-z0-9+/]+={0,2}$/.test(frame.image.slice('data:image/jpeg;base64,'.length))) return false;
    return !('time' in frame) || (typeof frame.time === 'number'
      && Number.isFinite(frame.time) && frame.time >= 0 && frame.time <= 300);
  })) return null;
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
    references: references as ReferenceFrame[],
    reasoningEffort: reasoningEffort as DeepSeekReasoningEffort | undefined,
    renderReview: renderReview as boolean | undefined,
    history: history as ChatHistoryItem[] | undefined,
  };
}
