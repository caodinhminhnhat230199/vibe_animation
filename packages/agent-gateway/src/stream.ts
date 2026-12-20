/** Bounded JSON & SSE stream parser for provider responses, emitting live reasoning/text deltas and usage stats. */

import { ChatChunks } from './chat-completions.js';

/** A delta with empty text only signals progress (for example streamed tool arguments). */
export interface StreamDelta {
  channel: 'reasoning' | 'assistant';
  text: string;
}

export interface StepUsage {
  inputTokens: number;
  outputTokens: number;
  cachedTokens: number;
  elapsedMs: number;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function num(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? Math.floor(value) : 0;
}

/** Normalize token usage across Responses (DeepSeek) and Chat Completions (9Router) replies. */
export function extractUsage(response: Record<string, unknown>, elapsedMs: number): StepUsage | null {
  const usage = response.usage;
  if (!isObject(usage)) return null;
  const details = isObject(usage.input_tokens_details) ? usage.input_tokens_details
    : isObject(usage.prompt_tokens_details) ? usage.prompt_tokens_details : undefined;
  const inputTokens = num(usage.input_tokens ?? usage.prompt_tokens);
  const outputTokens = num(usage.output_tokens ?? usage.completion_tokens);
  const cachedTokens = num(details?.cached_tokens ?? usage.prompt_cache_hit_tokens);
  if (inputTokens === 0 && outputTokens === 0 && cachedTokens === 0) return null;
  return { inputTokens, outputTokens, cachedTokens, elapsedMs: Math.max(0, Math.round(elapsedMs)) };
}

/**
 * Streams wrap every token in its own event (DeepSeek chunks are ~200 bytes per token), so the raw
 * stream may be this many times the content limit; each event line and the accumulated tool-call
 * arguments stay within `maxBytes`.
 */
const SSE_FRAMING_FACTOR = 16;

async function readSse(
  body: ReadableStream<Uint8Array>,
  maxBytes: number,
  onDelta?: (delta: StreamDelta) => void,
): Promise<Record<string, unknown>> {
  const maxStreamBytes = maxBytes * SSE_FRAMING_FACTOR;
  let argumentBytes = 0;
  const reader = body.getReader();
  const decoder = new TextDecoder('utf-8', { fatal: false });
  let size = 0;
  let buffer = '';
  let finalResponse: Record<string, unknown> | null = null;
  const fallbackOutput: unknown[] = [];
  let fallbackUsage: Record<string, unknown> | undefined;
  const toolCalls = new Map<string, { call_id: string; name: string; arguments: string }>();
  const chat = new ChatChunks();

  const processData = (raw: string) => {
    const trimmed = raw.trim();
    if (!trimmed || trimmed === '[DONE]') return;
    let parsed: unknown;
    try { parsed = JSON.parse(trimmed); } catch { return; }
    if (!isObject(parsed)) return;
    const type = typeof parsed.type === 'string' ? parsed.type : '';
    if (parsed.object === 'chat.completion.chunk' || (!type && Array.isArray(parsed.choices))) {
      const { reasoning, content, argumentChars } = chat.add(parsed);
      argumentBytes += argumentChars;
      if (argumentBytes > maxBytes) throw new Error('providerResponseTooLarge');
      if (reasoning) onDelta?.({ channel: 'reasoning', text: reasoning });
      if (content) onDelta?.({ channel: 'assistant', text: content });
      if (argumentChars) onDelta?.({ channel: 'assistant', text: '' }); // progress only: tool arguments are not shown
      return;
    }
    if ((type === 'response.completed' || type === 'response.incomplete') && isObject(parsed.response)) {
      finalResponse = parsed.response;
      return;
    }
    if ((type === 'response.reasoning_summary_text.delta' || type === 'response.reasoning.delta')
      && typeof parsed.delta === 'string' && parsed.delta) {
      onDelta?.({ channel: 'reasoning', text: parsed.delta });
      return;
    }
    if (type === 'response.output_text.delta' && typeof parsed.delta === 'string' && parsed.delta) {
      onDelta?.({ channel: 'assistant', text: parsed.delta });
      return;
    }
    if (type === 'response.output_item.added' && isObject(parsed.item) && parsed.item.type === 'function_call') {
      const id = typeof parsed.item.id === 'string' ? parsed.item.id : String(parsed.output_index ?? toolCalls.size);
      const callId = typeof parsed.item.call_id === 'string' ? parsed.item.call_id : id;
      const name = typeof parsed.item.name === 'string' ? parsed.item.name : '';
      toolCalls.set(id, { call_id: callId, name, arguments: typeof parsed.item.arguments === 'string' ? parsed.item.arguments : '' });
      return;
    }
    if (type === 'response.function_call_arguments.delta' && typeof parsed.delta === 'string') {
      const key = typeof parsed.item_id === 'string' ? parsed.item_id : String(parsed.output_index ?? 0);
      const entry = toolCalls.get(key);
      argumentBytes += parsed.delta.length;
      if (argumentBytes > maxBytes) throw new Error('providerResponseTooLarge');
      if (entry) entry.arguments += parsed.delta;
      onDelta?.({ channel: 'assistant', text: '' }); // progress only: tool arguments are not shown
      return;
    }
    if (type === 'response.output_item.done' && isObject(parsed.item)) {
      fallbackOutput.push(parsed.item);
      return;
    }
    if (isObject(parsed.usage)) {
      fallbackUsage = parsed.usage;
    }
  };

  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > maxStreamBytes) throw new Error('providerResponseTooLarge');
      buffer += decoder.decode(value, { stream: true });
      const lines = buffer.split(/\r?\n/);
      buffer = lines.pop() ?? '';
      if (buffer.length > maxBytes) throw new Error('providerResponseTooLarge');
      for (const line of lines) {
        if (line.length > maxBytes) throw new Error('providerResponseTooLarge');
        if (line.startsWith('data:')) processData(line.slice(5));
      }
    }
    buffer += decoder.decode();
    for (const line of buffer.split(/\r?\n/)) {
      if (line.startsWith('data:')) processData(line.slice(5));
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }

  if (finalResponse) return finalResponse;
  if (chat.seen) return chat.result();
  if (fallbackOutput.length > 0) {
    return { status: 'completed', output: fallbackOutput, ...(fallbackUsage ? { usage: fallbackUsage } : {}) };
  }
  if (toolCalls.size > 0) {
    return {
      status: 'completed',
      output: [...toolCalls.values()].map((call) => ({ type: 'function_call', ...call })),
      ...(fallbackUsage ? { usage: fallbackUsage } : {}),
    };
  }
  throw new Error('providerMalformed');
}

/** Reads either an SSE event-stream or a bounded JSON provider response. */
export async function readProviderResponse(
  response: Response,
  maxBytes: number,
  onDelta?: (delta: StreamDelta) => void,
): Promise<Record<string, unknown>> {
  if (!response.body) throw new Error('providerMalformed');
  const contentType = response.headers.get('content-type')?.toLowerCase() ?? '';
  if (contentType.includes('text/event-stream')) {
    return readSse(response.body, maxBytes, onDelta);
  }
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > maxBytes) throw new Error('providerResponseTooLarge');
      chunks.push(value);
    }
  } finally {
    await reader.cancel().catch(() => {});
    reader.releaseLock();
  }
  try {
    const parsed: unknown = JSON.parse(Buffer.concat(chunks).toString('utf8'));
    if (isObject(parsed)) return parsed;
  } catch { /* Fail closed below. */ }
  throw new Error('providerMalformed');
}
