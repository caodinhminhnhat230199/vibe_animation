/**
 * OpenAI Chat Completions bridge for 9Router (a local router in front of many models). The planner keeps its
 * transcript in the Responses format it uses for DeepSeek, so compaction and tool-call handling stay shared:
 * requests convert that transcript to chat messages, and replies convert back to Responses output items.
 */

/** 9Router's default OpenAI-compatible endpoint. */
export const NINEROUTER_BASE_URL = 'http://localhost:20128/v1';

type Json = Record<string, unknown>;

function isObject(value: unknown): value is Json {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Responses content (a string or input_text/output_text/input_image parts) as chat content. */
function chatContent(content: unknown): string | Json[] {
  if (!Array.isArray(content)) return typeof content === 'string' ? content : '';
  return content.flatMap((part): Json[] => {
    if (!isObject(part)) return [];
    if ((part.type === 'input_text' || part.type === 'output_text' || part.type === 'text') && typeof part.text === 'string') {
      return [{ type: 'text', text: part.text }];
    }
    if (part.type === 'input_image' && typeof part.image_url === 'string') {
      return [{ type: 'image_url', image_url: { url: part.image_url } }];
    }
    return [];
  });
}

function textOf(content: string | Json[]): string {
  return typeof content === 'string' ? content
    : content.flatMap((part) => (part.type === 'text' && typeof part.text === 'string' ? [part.text] : [])).join('\n');
}

/**
 * Converts the planner's Responses-format transcript to chat messages. Function calls that follow each other
 * become one assistant message with `tool_calls`; each output becomes a `tool` message (text only, as chat
 * requires), and the images of a turn's outputs follow in one user message after all of its tool messages.
 */
export function toChatMessages(instructions: string, items: readonly unknown[]): Json[] {
  const messages: Json[] = [{ role: 'system', content: instructions }];
  let assistant: Json | null = null;
  let images: Json[] = [];
  const flushAssistant = () => {
    if (!assistant) return;
    if ((assistant.tool_calls as Json[]).length === 0) delete assistant.tool_calls;
    messages.push(assistant);
    assistant = null;
  };
  const flushImages = () => {
    if (images.length === 0) return;
    messages.push({ role: 'user', content: [{ type: 'text', text: 'Draft previews from the tool results above.' }, ...images] });
    images = [];
  };
  for (const item of items) {
    if (!isObject(item)) continue;
    if (item.type === 'function_call') {
      assistant ??= { role: 'assistant', content: null, tool_calls: [] };
      (assistant.tool_calls as Json[]).push({ id: item.call_id, type: 'function',
        function: { name: item.name, arguments: typeof item.arguments === 'string' ? item.arguments : JSON.stringify(item.arguments ?? {}) } });
      continue;
    }
    if (item.type === 'message' && item.role === 'assistant') {
      flushAssistant();
      flushImages();
      assistant = { role: 'assistant', content: textOf(chatContent(item.content)) || null, tool_calls: [] };
      continue;
    }
    flushAssistant();
    if (item.type === 'function_call_output') {
      const content = chatContent(item.output);
      messages.push({ role: 'tool', tool_call_id: item.call_id, content: textOf(content) || 'ok' });
      if (Array.isArray(content)) images.push(...content.filter((part) => part.type === 'image_url'));
      continue;
    }
    flushImages();
    if (item.role === 'user' || item.role === 'assistant') {
      messages.push({ role: item.role, content: chatContent(item.content) });
    }
  }
  flushAssistant();
  flushImages();
  // A retry after a text-only reply would end on the assistant, which some models take as a reply to continue.
  const last = messages.at(-1);
  if (last?.role === 'assistant' && !last.tool_calls) messages.push({ role: 'user', content: 'Continue.' });
  return messages;
}

/** A chat completion as a Responses-style reply: `status`, `output` items and `usage`. */
export function fromChatCompletion(response: Json): Json {
  const choice = Array.isArray(response.choices) ? response.choices[0] : undefined;
  if (!isObject(choice) || !isObject(choice.message)) throw new Error('providerMalformed');
  const { message } = choice;
  const output: Json[] = [];
  if (typeof message.content === 'string' && message.content.trim()) {
    output.push({ type: 'message', role: 'assistant', content: [{ type: 'output_text', text: message.content }] });
  }
  const calls = Array.isArray(message.tool_calls) ? message.tool_calls : [];
  calls.forEach((call, index) => {
    if (!isObject(call) || !isObject(call.function)) throw new Error('providerMalformed');
    output.push({ type: 'function_call', call_id: typeof call.id === 'string' && call.id ? call.id : `call_${index}`,
      name: call.function.name, arguments: call.function.arguments ?? '' });
  });
  return {
    status: choice.finish_reason === 'length' ? 'incomplete' : 'completed',
    ...(choice.finish_reason === 'length' ? { incomplete_details: { reason: 'max_output_tokens' } } : {}),
    output,
    ...(isObject(response.usage) ? { usage: response.usage } : {}),
  };
}

/** Accumulates streamed `chat.completion.chunk` events into one chat completion. */
export class ChatChunks {
  private content = '';
  private finish: unknown = null;
  private usage?: Json;
  private calls = new Map<number, { id: string; name: string; arguments: string }>();
  seen = false;

  /** Folds one chunk in; returns the text it added per channel and whether tool arguments grew. */
  add(chunk: Json): { reasoning: string; content: string; argumentChars: number } {
    this.seen = true;
    if (isObject(chunk.usage)) this.usage = chunk.usage;
    const choice = Array.isArray(chunk.choices) ? chunk.choices[0] : undefined;
    const delta = isObject(choice) && isObject(choice.delta) ? choice.delta : {};
    if (isObject(choice) && choice.finish_reason) this.finish = choice.finish_reason;
    const reasoning = typeof delta.reasoning_content === 'string' ? delta.reasoning_content
      : typeof delta.reasoning === 'string' ? delta.reasoning : '';
    const content = typeof delta.content === 'string' ? delta.content : '';
    this.content += content;
    let argumentChars = 0;
    for (const part of Array.isArray(delta.tool_calls) ? delta.tool_calls : []) {
      if (!isObject(part)) continue;
      const index = typeof part.index === 'number' ? part.index : this.calls.size;
      const entry = this.calls.get(index) ?? { id: '', name: '', arguments: '' };
      if (typeof part.id === 'string') entry.id = part.id;
      const fn = isObject(part.function) ? part.function : {};
      if (typeof fn.name === 'string') entry.name += fn.name;
      if (typeof fn.arguments === 'string') {
        entry.arguments += fn.arguments;
        argumentChars += fn.arguments.length;
      }
      this.calls.set(index, entry);
    }
    return { reasoning, content, argumentChars };
  }

  result(): Json {
    const toolCalls = [...this.calls.entries()].sort(([a], [b]) => a - b).map(([, call]) => ({
      id: call.id, type: 'function', function: { name: call.name, arguments: call.arguments },
    }));
    return {
      choices: [{ message: { role: 'assistant', content: this.content || null,
        ...(toolCalls.length ? { tool_calls: toolCalls } : {}) }, finish_reason: this.finish }],
      ...(this.usage ? { usage: this.usage } : {}),
    };
  }
}
