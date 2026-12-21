/** `format: 'svg'`: a rendering of an attached SVG file, which `import_reference_svg` imports exactly. */
export interface ReferenceFrame { image: string; time?: number; timing?: string; format?: 'svg' }
export interface ChatHistoryItem { role: 'user' | 'assistant'; text: string }
export type DeepSeekReasoningEffort = 'none' | 'low' | 'high' | 'max';
export const MAX_DEEPSEEK_BODY = 1024 * 1024;
export const REFERENCE_DATA_PREFIX = 'data:image/jpeg;base64,';
const REASONING_EFFORTS = new Set<DeepSeekReasoningEffort>(['none', 'low', 'high', 'max']);

export function expansionAllowed(commands: unknown): boolean {
  if (!Array.isArray(commands)) return true;
  return commands.every((command) => command?.op !== 'duplicate'
    && (command?.op !== 'keyed' || !Array.isArray(command.commands)
      || command.commands.every((child: { op?: unknown } | null) => child?.op !== 'duplicate')));
}

export function validReferenceFrames(value: unknown): value is ReferenceFrame[] {
  return Array.isArray(value) && value.length <= 5 && value.every((frame: unknown) => {
    if (!frame || typeof frame !== 'object' || !('image' in frame) || typeof frame.image !== 'string'
      || frame.image.length > 180_000 || !frame.image.startsWith(REFERENCE_DATA_PREFIX + '/9j/')
      || !/^[A-Za-z0-9+/]+={0,2}$/.test(frame.image.slice(REFERENCE_DATA_PREFIX.length))) return false;
    if ('timing' in frame && (typeof frame.timing !== 'string' || frame.timing.length > 2000)) return false;
    if ('format' in frame && frame.format !== 'svg') return false;
    return !('time' in frame) || (typeof frame.time === 'number'
      && Number.isFinite(frame.time) && frame.time >= 0 && frame.time <= 300);
  });
}

/** Up to 12 earlier chat turns, each 1..=1024 characters. */
export function validHistory(value: unknown): value is ChatHistoryItem[] {
  return Array.isArray(value) && value.length <= 12 && value.every((item: unknown) =>
    typeof item === 'object' && item !== null
    && ('role' in item) && (item.role === 'user' || item.role === 'assistant')
    && ('text' in item) && typeof item.text === 'string' && item.text.trim().length > 0 && item.text.length <= 1024);
}

export function deepseekOptions(input: Record<string, unknown>) {
  const { apiKey, model, references = [], reasoningEffort, renderReview, history } = input;
  if (typeof apiKey !== 'string' || !/^[!-~]{1,256}$/.test(apiKey)
    || (model !== 'deepseek-flash' && model !== 'deepseek-v4-pro')
    || !validReferenceFrames(references)
    || (model !== 'deepseek-flash' && references.length > 0)) return null;
  if (reasoningEffort !== undefined
    && (typeof reasoningEffort !== 'string' || !REASONING_EFFORTS.has(reasoningEffort as DeepSeekReasoningEffort))) {
    return null;
  }
  if (renderReview !== undefined && typeof renderReview !== 'boolean') return null;
  if (renderReview === true && model !== 'deepseek-flash') return null;
  if (history !== undefined && !validHistory(history)) return null;
  return {
    key: apiKey,
    model,
    references,
    reasoningEffort: reasoningEffort as DeepSeekReasoningEffort | undefined,
    renderReview: renderReview as boolean | undefined,
    history: history as ChatHistoryItem[] | undefined,
  };
}

export function referenceLabel({ time, timing, format }: ReferenceFrame, index: number): string {
  const label = format === 'svg' ? `SVG reference (index ${index}): import it exactly with import_reference_svg`
    : time === undefined ? `Reference image (index ${index})` : `Video frame at ${time.toFixed(2)} s`;
  return timing ? `${label}. ${timing}` : label;
}

export function referenceInput(prompt: string, frames: ReferenceFrame[]) {
  return { role: 'user', content: [
    { type: 'input_text', text: prompt },
    ...frames.flatMap((frame, index) => [
      { type: 'input_text', text: referenceLabel(frame, index) },
      { type: 'input_image', image_url: frame.image },
    ]),
  ] };
}
