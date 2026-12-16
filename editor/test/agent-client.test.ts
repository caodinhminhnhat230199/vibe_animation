import { describe, expect, it, vi } from 'vitest';
import { runAgent } from '../src/core/agent-client';

const runId = 'cc6e610f-f0a0-470f-9d90-89c7f2135f41';
const callId = '99141f71-0b7e-4c21-8cfd-9f0e8f8ce773';
const plan = { type: 'plan', runId, text: 'Create a box' };
const call = { type: 'tool_call', runId, callId, name: 'create_shape', args: { kind: 'rect' } };
const result = { type: 'tool_result', runId, callId };
const done = { type: 'done', runId, steps: 1 };

function stream(events: object[]) {
  const bytes = new TextEncoder().encode(events.map((event) => JSON.stringify(event) + '\n').join(''));
  return new Response(new ReadableStream({ start(controller) {
    controller.enqueue(bytes.slice(0, 50));
    controller.enqueue(bytes.slice(50));
    controller.close();
  } }));
}

describe('editor gateway client', () => {
  it('executes a fragmented proposal and posts the browser result to the matching run', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    const execute = vi.fn(() => ({ kind: 'json' as const, value: { created: [42] } }));
    await runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher, execute });
    expect(execute).toHaveBeenCalledExactlyOnceWith('create_shape', { kind: 'rect' });
    expect(fetcher.mock.calls[0]?.[0]).toBe('http://localhost:8787/v1/agent/run');
    expect(JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body))).toEqual({
      provider: 'mock', prompt: 'Create a box', allowedTools: ['create_shape'],
    });
    expect(fetcher.mock.calls[1]?.[0]).toBe(`http://localhost:8787/v1/agent/runs/${runId}/results`);
    expect(JSON.parse(String(fetcher.mock.calls[1]?.[1]?.body))).toEqual({
      callId, result: { kind: 'json', value: { created: [42] } },
    });
  });

  it.each([
    ['a disallowed tool', [plan, { ...call, name: 'other' }]],
    ['a mismatched run', [plan, { ...call, runId: callId }]],
    ['completion without any calls', [plan, { ...done, steps: 0 }]],
  ])('rejects %s before executing edits', async (_label, events) => {
    const execute = vi.fn();
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher: vi.fn().mockResolvedValue(stream(events)), execute,
    })).rejects.toThrow('Invalid agent response');
    expect(execute).not.toHaveBeenCalled();
  });

  it('stops when a result upload is rejected', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockResolvedValueOnce(new Response(null, { status: 409 }));
    const execute = vi.fn(() => ({ kind: 'json' as const, value: {} }));
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher, execute })).rejects.toThrow('Gateway rejected a tool result (409)');
    expect(execute).toHaveBeenCalledOnce();
  });
});
