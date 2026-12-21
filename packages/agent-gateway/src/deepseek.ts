/** `format: 'svg'`: a rendering of an attached SVG file, which `import_reference_svg` imports exactly. */
export interface ReferenceFrame { image: string; time?: number; timing?: string; format?: 'svg'; kind?: 'flat'; analysis?: string }
export interface ChatHistoryItem { role: 'user' | 'assistant'; text: string }
export type DeepSeekReasoningEffort = 'none' | 'low' | 'high' | 'max';
/** Fits up to 5 max-size reference frames (5 × 450,000 = 2,250,000 chars) plus prompt, history and JSON overhead. */
export const MAX_DEEPSEEK_BODY = 2_600_000;
export const MAX_REFERENCE_IMAGE_LENGTH = 450_000;
export const REFERENCE_DATA_PREFIX = 'data:image/jpeg;base64,';
export const REFERENCE_PNG_PREFIX = 'data:image/png;base64,';
const REASONING_EFFORTS = new Set<DeepSeekReasoningEffort>(['none', 'low', 'high', 'max']);

export function referenceImageData(image: string): { mimeType: 'image/jpeg' | 'image/png'; data: string } {
  if (image.startsWith(REFERENCE_PNG_PREFIX)) {
    return { mimeType: 'image/png', data: image.slice(REFERENCE_PNG_PREFIX.length) };
  }
  return { mimeType: 'image/jpeg', data: image.slice(REFERENCE_DATA_PREFIX.length) };
}

export function expansionAllowed(commands: unknown): boolean {
  if (!Array.isArray(commands)) return true;
  return commands.every((command) => command?.op !== 'duplicate'
    && (command?.op !== 'keyed' || !Array.isArray(command.commands)
      || command.commands.every((child: { op?: unknown } | null) => child?.op !== 'duplicate')));
}

function validReferenceImage(image: string): boolean {
  if (image.length > MAX_REFERENCE_IMAGE_LENGTH) return false;
  if (image.startsWith(`${REFERENCE_DATA_PREFIX}/9j/`)) {
    return /^[A-Za-z0-9+/]+={0,2}$/.test(image.slice(REFERENCE_DATA_PREFIX.length));
  }
  if (image.startsWith(`${REFERENCE_PNG_PREFIX}iVBORw0KGgo`)) {
    return /^[A-Za-z0-9+/]+={0,2}$/.test(image.slice(REFERENCE_PNG_PREFIX.length));
  }
  return false;
}

export function validReferenceFrames(value: unknown): value is ReferenceFrame[] {
  return Array.isArray(value) && value.length <= 5 && value.every((frame: unknown) => {
    if (!frame || typeof frame !== 'object' || !('image' in frame) || typeof frame.image !== 'string'
      || !validReferenceImage(frame.image)) return false;
    if ('timing' in frame && (typeof frame.timing !== 'string' || frame.timing.length > 2000)) return false;
    if ('analysis' in frame && (typeof frame.analysis !== 'string' || frame.analysis.length > 600)) return false;
    if ('kind' in frame && frame.kind !== 'flat') return false;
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

export function referenceLabel({ time, timing, format, kind, analysis }: ReferenceFrame, index: number): string {
  const label = format === 'svg' ? `SVG reference (index ${index}): import it exactly with import_reference_svg`
    : time !== undefined ? `Video frame at ${time.toFixed(2)} s`
      : kind === 'flat' ? `Reference image (index ${index}, flat art: prefer trace_reference)`
        : `Reference image (index ${index})`;
  return [label, timing, analysis].filter(Boolean).join('. ');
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
