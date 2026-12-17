import { describe, expect, it } from 'vitest';
import { extractUsage, readProviderResponse, type StreamDelta } from '../src/stream.js';

describe('SSE and JSON provider response reader', () => {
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
});
