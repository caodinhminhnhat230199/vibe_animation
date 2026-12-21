import { CLI_PROVIDERS, EFFORT } from './setup.js';
import type { CliProvider } from './cli-agents.js';
import { deepseekOptions, validHistory, validReferenceFrames, type ChatHistoryItem, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
import type { ProviderName } from './providers.js';

export interface ByokOptions {
  provider: ProviderName;
  key: string;
  model: string;
  references: ReferenceFrame[];
  reasoningEffort?: DeepSeekReasoningEffort;
  renderReview?: boolean;
  history?: ChatHistoryItem[];
}
/** A run planned by an agent CLI signed in on this computer; no key: the CLI holds the sign-in. */
export interface CliOptions {
  provider: CliProvider;
  /** Empty: the CLI's own default model. */
  model: string;
  /** A reasoning effort the model lists (`/v1/agent/local`); absent: the CLI's default. */
  effort?: string;
  references: ReferenceFrame[];
  history?: ChatHistoryItem[];
  qualityMode?: boolean;
}

export function parseByokOptions(input: Record<string, unknown>): ByokOptions | null {
  const { provider, model } = input;
  if (provider !== 'deepseek' || typeof model !== 'string') return null;
  const settings = deepseekOptions({ ...input, model: model.trim() });
  return settings ? { provider, ...settings } : null;
}

export function parseCliOptions(input: Record<string, unknown>): CliOptions | null {
  const { provider, model = '', effort, apiKey, references = [], history, qualityMode } = input;
  if (effort !== undefined && (typeof effort !== 'string' || !EFFORT.test(effort))) return null;
  if (qualityMode !== undefined && typeof qualityMode !== 'boolean') return null;
  if (!CLI_PROVIDERS.includes(provider as CliProvider) || (apiKey !== undefined && apiKey !== '')) return null;
  if (typeof model !== 'string' || !/^([A-Za-z0-9][A-Za-z0-9._:/[\]-]{0,127})?$/.test(model.trim()) || !validReferenceFrames(references)) return null;
  if (history !== undefined && !validHistory(history)) return null;
  return { provider: provider as CliProvider, model: model.trim(), ...(effort ? { effort } : {}), references,
    ...(qualityMode !== undefined ? { qualityMode } : {}),
    history: history as ChatHistoryItem[] | undefined };
}
