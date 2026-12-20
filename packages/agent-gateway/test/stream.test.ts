import { describe, expect, it } from 'vitest';
import { extractUsage, readProviderResponse, type StreamDelta } from '../src/stream.js';

describe('SSE and JSON provider response reader', () => {
  it('assembles 9Router chat completion chunks into one reply with tool calls and usage', async () => {
    const chunk = (delta: unknown, extra: Record<string, unknown> = {}) =>
      `data: ${JSON.stringify({ object: 'chat.completion.chunk', choices: [{ index: 0, delta, ...extra }] })}\n\n`;
    const sse = [
      chunk({ reasoning_content: 'Think.' }),
      chunk({ content: 'Building.' }),
      chunk({ tool_calls: [{ index: 0, id: 'c1', type: 'function', function: { name: 'create_shape', arguments: '{"ki' } }] }),
      chunk({ tool_calls: [{ index: 0, function: { arguments: 'nd":"rect"}' } }] }, { finish_reason: 'tool_calls' }),
      `data: ${JSON.stringify({ object: 'chat.completion.chunk', choices: [], usage: { prompt_tokens: 900, completion_tokens: 40, prompt_tokens_details: { cached_tokens: 600 } } })}\n\n`,
      'data: [DONE]\n\n',
    ].join('');
    const response = new Response(sse, { headers: { 'content-type': 'text/event-stream' } });
    const deltas: StreamDelta[] = [];
    const parsed = await readProviderResponse(response, 1024 * 1024, (d) => deltas.push(d));
    expect(deltas).toEqual([
      { channel: 'reasoning', text: 'Think.' },
      { channel: 'assistant', text: 'Building.' },
      { channel: 'assistant', text: '' },
      { channel: 'assistant', text: '' },
    ]);
    expect(parsed.choices).toEqual([{ finish_reason: 'tool_calls', message: { role: 'assistant', content: 'Building.',
      tool_calls: [{ id: 'c1', type: 'function', function: { name: 'create_shape', arguments: '{"kind":"rect"}' } }] } }]);
    expect(extractUsage(parsed, 10)).toEqual({ inputTokens: 900, outputTokens: 40, cachedTokens: 600, elapsedMs: 10 });
  });

  it('streams reasoning and assistant deltas incrementally and returns completed response', async () => {
    const sse = [
      'event: response.reasoning_summary_text.delta',
      'data: {"type":"response.reasoning_summary_text.delta","delta":"Planning neon grid..."}',
      '',
      'event: response.output_text.delta',
      'data: {"type":"response.output_text.delta","delta":"Building template button."}',
      '',
      'event: response.completed',
      'data: {"type":"response.completed","response":{"status":"completed","output":[{"type":"function_call","call_id":"c1","name":"validate","arguments":"{}"}],"usage":{"input_tokens":1200,"output_tokens":340,"input_tokens_details":{"cached_tokens":800}}}}',
      '',
    ].join('\n');
    const chunks = [sse.slice(0, 90), sse.slice(90, 200), sse.slice(200)];
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        const enc = new TextEncoder();
        for (const chunk of chunks) controller.enqueue(enc.encode(chunk));
        controller.close();
      },
    });
    const response = new Response(stream, { headers: { 'content-type': 'text/event-stream; charset=utf-8' } });
    const deltas: StreamDelta[] = [];
    const parsed = await readProviderResponse(response, 1024 * 1024, (d) => deltas.push(d));
    expect(deltas).toEqual([
      { channel: 'reasoning', text: 'Planning neon grid...' },
      { channel: 'assistant', text: 'Building template button.' },
    ]);
    expect(parsed.status).toBe('completed');
    expect(extractUsage(parsed, 1420.4)).toEqual({
      inputTokens: 1200,
      outputTokens: 340,
      cachedTokens: 800,
      elapsedMs: 1420,
    });
  });

  it('rejects oversized SSE streams cleanly', async () => {
    const big = `data: {"type":"response.output_text.delta","delta":"${'x'.repeat(2048)}"}\n\n`;
    const response = new Response(big, { headers: { 'content-type': 'text/event-stream' } });
    await expect(readProviderResponse(response, 512)).rejects.toThrow('providerResponseTooLarge');
  });

  it('bounds SSE content, not per-token framing, so long reasoning streams succeed', async () => {
    // DeepSeek wraps each token in ~200 bytes of chunk JSON: 3,000 events here are ~6x maxBytes.
    const event = (text: string) => `data: {"id":"x","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"reasoning_content":"${text}"},"finish_reason":null}],"pad":"${'p'.repeat(150)}"}\n\n`;
    const body = Array.from({ length: 3000 }, () => event('t')).join('')
      + 'data: {"type":"response.completed","response":{"status":"completed","output":[]}}\n\n';
    const maxBytes = 100_000;
    expect(body.length).toBeGreaterThan(5 * maxBytes);
    const response = new Response(body, { headers: { 'content-type': 'text/event-stream' } });
    const parsed = await readProviderResponse(response, maxBytes);
    expect(parsed.status).toBe('completed');
  });

  it('rejects an SSE stream beyond sixteen times the content limit', async () => {
    const line = `data: {"type":"response.output_text.delta","delta":"${'x'.repeat(400)}"}\n\n`;
    const response = new Response(line.repeat(200), { headers: { 'content-type': 'text/event-stream' } });
    await expect(readProviderResponse(response, 4096)).rejects.toThrow('providerResponseTooLarge');
  });

  it('rejects an SSE line that never ends', async () => {
    const response = new Response(`data: ${'x'.repeat(4096)}`, { headers: { 'content-type': 'text/event-stream' } });
    await expect(readProviderResponse(response, 1024)).rejects.toThrow('providerResponseTooLarge');
  });

  it('rejects tool-call arguments beyond the content limit', async () => {
    const added = 'data: {"type":"response.output_item.added","item":{"type":"function_call","id":"f","call_id":"c","name":"t","arguments":""}}\n\n';
    const delta = `data: {"type":"response.function_call_arguments.delta","item_id":"f","delta":"${'a'.repeat(200)}"}\n\n`;
    const response = new Response(added + delta.repeat(10), { headers: { 'content-type': 'text/event-stream' } });
    await expect(readProviderResponse(response, 1024)).rejects.toThrow('providerResponseTooLarge');
  });
});

