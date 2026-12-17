export interface ReferenceFrame { image: string; time?: number }
export interface ChatHistoryItem { role: 'user' | 'assistant'; text: string }
export type DeepSeekReasoningEffort = 'none' | 'low' | 'high' | 'max';
export const MAX_DEEPSEEK_BODY = 1024 * 1024;
const REASONING_EFFORTS = new Set<DeepSeekReasoningEffort>(['none', 'low', 'high', 'max']);

export function expansionAllowed(commands: unknown): boolean {
  if (!Array.isArray(commands)) return true;
  return commands.every((command) => command?.op !== 'duplicate'
    && (command?.op !== 'keyed' || !Array.isArray(command.commands)
      || command.commands.every((child: { op?: unknown } | null) => child?.op !== 'duplicate')));
}

export function deepseekOptions(input: Record<string, unknown>) {
  const { apiKey, model, references = [], reasoningEffort, renderReview, history } = input;
  if (typeof apiKey !== 'string' || !/^[!-~]{1,256}$/.test(apiKey)
    || (model !== 'deepseek-flash' && model !== 'deepseek-v4-pro')
    || !Array.isArray(references) || references.length > 5
    || (model !== 'deepseek-flash' && references.length > 0)) return null;
  if (reasoningEffort !== undefined
    && (typeof reasoningEffort !== 'string' || !REASONING_EFFORTS.has(reasoningEffort as DeepSeekReasoningEffort))) {
    return null;
  }
  if (renderReview !== undefined && typeof renderReview !== 'boolean') return null;
  if (renderReview === true && model !== 'deepseek-flash') return null;
  if (history !== undefined && (!Array.isArray(history) || history.length > 12 || !history.every((item) =>
    item && typeof item === 'object'
    && ('role' in item) && (item.role === 'user' || item.role === 'assistant')
    && ('text' in item) && typeof item.text === 'string' && item.text.trim().length > 0 && item.text.length <= 1024))) {
    return null;
  }
  if (!references.every((frame: unknown) => {
    if (!frame || typeof frame !== 'object' || !('image' in frame) || typeof frame.image !== 'string'
      || frame.image.length > 180_000 || !frame.image.startsWith('data:image/jpeg;base64,/9j/')
      || !/^[A-Za-z0-9+/]+={0,2}$/.test(frame.image.slice('data:image/jpeg;base64,'.length))) return false;
    return !('time' in frame) || (typeof frame.time === 'number'
      && Number.isFinite(frame.time) && frame.time >= 0 && frame.time <= 300);
  })) return null;
  return {
    key: apiKey,
    model,
    references: references as ReferenceFrame[],
    reasoningEffort: reasoningEffort as DeepSeekReasoningEffort | undefined,
    renderReview: renderReview as boolean | undefined,
    history: history as ChatHistoryItem[] | undefined,
  };
}

export function referenceInput(prompt: string, frames: ReferenceFrame[]) {
  return { role: 'user', content: [
    { type: 'input_text', text: prompt },
    ...frames.flatMap(({ image, time }, index) => [
      { type: 'input_text', text: time === undefined ? `Reference image (index ${index})` : `Video frame at ${time.toFixed(2)} s` },
      { type: 'input_image', image_url: image },
    ]),
  ] };
}
