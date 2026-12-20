import { deepseekOptions, type ChatHistoryItem, type DeepSeekReasoningEffort, type ReferenceFrame } from './deepseek.js';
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

export function parseByokOptions(input: Record<string, unknown>): ByokOptions | null {
  const { provider, model } = input;
  if (provider !== 'deepseek' || typeof model !== 'string') return null;
  const settings = deepseekOptions({ ...input, model: model.trim() });
  return settings ? { provider, ...settings } : null;
}
