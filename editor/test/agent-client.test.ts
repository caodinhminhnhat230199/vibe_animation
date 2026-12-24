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

  it('requests and delivers a bounded checklist without executing it as an edit', async () => {
    const checklist = { parts: 'Body', timeline: '200 ms', states: 'Closed / open',
      checks: [{ label: 'Click toggles', status: 'met' }] };
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(stream([plan, { type: 'checklist', runId, checklist }, call, result, done]))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    const onChecklist = vi.fn();
    const execute = vi.fn(() => ({ kind: 'json' as const, value: {} }));
    await runAgent({ url: 'http://localhost:8787', prompt: 'Build a lock', tools: ['create_shape'],
      deepseek: { model: 'deepseek-flash', apiKey: 'fake-key', references: [] },
      signal: new AbortController().signal, fetcher, execute, onChecklist });
    expect(JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body))).toMatchObject({ draftChecklist: true });
    expect(onChecklist).toHaveBeenCalledExactlyOnceWith(checklist);
    expect(execute).toHaveBeenCalledExactlyOnceWith('create_shape', { kind: 'rect' });
  });

  it.each([
    ['a disallowed tool', [plan, { ...call, name: 'other' }]],
    ['a mismatched run', [plan, { ...call, runId: callId }]],
    ['a malformed checklist', [plan, { type: 'checklist', runId, checklist: {} }]],
    ['completion without any calls', [plan, { ...done, steps: 0 }]],
  ])('rejects %s before executing edits', async (_label, events) => {
    const execute = vi.fn();
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher: vi.fn().mockResolvedValue(stream(events)), execute,
    })).rejects.toThrow('Invalid agent response');
    expect(execute).not.toHaveBeenCalled();
  });

  it('hands a question to the editor and uploads the answer, and refuses one nobody asked for', async () => {
    const question = { ...call, name: 'ask_user', args: { question: 'Which style?', options: ['Pixel art', 'Ink'] } };
    const run = (events: object[], onAsk?: () => Promise<string | null>) => {
      const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream(events)).mockResolvedValueOnce(new Response(null, { status: 204 }));
      return { fetcher, outcome: runAgent({ url: 'http://localhost:8787', prompt: 'Draw a cat', tools: ['create_shape'],
        deepseek: { model: 'deepseek-flash', apiKey: 'fake-key', references: [] },
        signal: new AbortController().signal, fetcher, execute: vi.fn(), ...(onAsk && { onAsk }) }) };
    };
    const onAsk = vi.fn(async () => 'Ink');
    const { fetcher, outcome } = run([plan, question, result, { ...done, reply: 'Here it is.' }], onAsk);
    expect(await outcome).toEqual({ stepLimitReached: false, reply: 'Here it is.' });
    expect(onAsk).toHaveBeenCalledExactlyOnceWith('Which style?', ['Pixel art', 'Ink']);
    expect(JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body))).toMatchObject({ askUser: true, allowedTools: ['create_shape'] });
    expect(JSON.parse(String(fetcher.mock.calls[1]?.[1]?.body))).toEqual({ callId, result: { kind: 'json', value: { answer: 'Ink' } } });

    const silent = run([plan, question]);
    await expect(silent.outcome).rejects.toThrow('Invalid agent response');
    expect(JSON.parse(String(silent.fetcher.mock.calls[0]?.[1]?.body))).not.toHaveProperty('askUser');
    await expect(run([plan, { ...question, args: { question: 'x'.repeat(501) } }], onAsk).outcome).rejects.toThrow('Invalid agent response');
  });

  it('stops when a result upload is rejected', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockResolvedValueOnce(new Response(null, { status: 409 }));
    const execute = vi.fn(() => ({ kind: 'json' as const, value: {} }));
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher, execute })).rejects.toThrow('Gateway rejected a tool result (409)');
    expect(execute).toHaveBeenCalledOnce();
  });

  it('rejects a result over the UTF-8 limit before posting', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, call, result, done]));
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher,
      execute: () => ({ kind: 'json', value: '界'.repeat(3 * 1024 * 1024) }),
    })).rejects.toThrow('8 MiB');
    expect(fetcher).toHaveBeenCalledOnce();
  });

  it('stops posting when the cumulative upload budget is exhausted', async () => {
    const events = [plan, ...Array.from({ length: 5 }, (_, i) => {
      const id = callId.slice(0, -1) + i;
      return [{ ...call, callId: id }, { ...result, callId: id }];
    }).flat()];
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream(events))
      .mockImplementation(async () => new Response(null, { status: 204 }));
    const value = 'a'.repeat(7 * 1024 * 1024);
    await expect(runAgent({ url: 'http://localhost:8787', prompt: 'Create a box', tools: ['create_shape'],
      signal: new AbortController().signal, fetcher, execute: () => ({ kind: 'json', value }),
    })).rejects.toThrow('32 MiB');
    expect(fetcher).toHaveBeenCalledTimes(5); // one start and four results
  });

  it('allows up to 128 steps for DeepSeek runs, reports stepLimitReached, and keeps mock runs capped at 12', async () => {
    const deepseekEvents = (count: number, extra: Record<string, unknown> = {}) => [plan, ...Array.from({ length: count }, (_, i) => {
      const id = `${callId.slice(0, -2)}${i.toString(16).padStart(2, '0')}`;
      return [{ ...call, callId: id }, { ...result, callId: id }];
    }).flat(), { ...done, steps: count, ...extra }];
    const okFetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream(deepseekEvents(70, { stepLimitReached: true })))
      .mockImplementation(async () => new Response(null, { status: 204 }));
    const outcome = await runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Build neon button',
      tools: ['create_shape'],
      deepseek: { model: 'deepseek-flash', apiKey: 'test-key', references: [] },
      signal: new AbortController().signal,
      fetcher: okFetcher,
      execute: () => ({ kind: 'json', value: { created: [2] } }),
    });
    expect(outcome).toEqual({ stepLimitReached: true });
    expect(okFetcher).toHaveBeenCalledTimes(71);

    const mockFetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream(deepseekEvents(13)))
      .mockImplementation(async () => new Response(null, { status: 204 }));
    await expect(runAgent({
      url: 'http://localhost:8787',
      prompt: 'Create a box',
      tools: ['create_shape'],
      signal: new AbortController().signal,
      fetcher: mockFetcher,
      execute: () => ({ kind: 'json', value: { created: [2] } }),
    })).rejects.toThrow('Invalid agent response');
  });

  it('surfaces explicit gateway and provider error codes to the editor UI', async () => {
    const cases: Array<[string, string]> = [
      ['providerParallelCalls', 'too many parallel tool calls'],
      ['providerMalformed', 'malformed tool call'],
      ['providerHttp400', 'HTTP 400'],
      ['providerHttp503', 'server error'],
      ['customGatewayFailure', '(customGatewayFailure)'],
    ];
    for (const [code, expected] of cases) {
      const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, { type: 'error', runId, code }]));
      await expect(runAgent({
        url: 'http://localhost:8787',
        prompt: 'Create a box',
        tools: ['create_shape'],
        signal: new AbortController().signal,
        fetcher,
        execute: () => ({ kind: 'json', value: {} }),
      })).rejects.toThrow(expected);
    }
  });

  it('retries once on a transient result-upload network error and stops when aborted or failing twice', async () => {
    const recoveredFetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    await runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Create a box',
      tools: ['create_shape'],
      signal: new AbortController().signal,
      fetcher: recoveredFetcher,
      execute: () => ({ kind: 'json', value: { created: [2] } }),
    });
    expect(recoveredFetcher).toHaveBeenCalledTimes(3);

    const failingFetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockRejectedValueOnce(new TypeError('Failed to fetch'))
      .mockRejectedValueOnce(new TypeError('Failed to fetch'));
    await expect(runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Create a box',
      tools: ['create_shape'],
      signal: new AbortController().signal,
      fetcher: failingFetcher,
      execute: () => ({ kind: 'json', value: { created: [2] } }),
    })).rejects.toThrow('Lost connection to the local AI gateway while sending a tool result.');
    expect(failingFetcher).toHaveBeenCalledTimes(3);

    const controller = new AbortController();
    const abortedFetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockImplementationOnce(async () => {
        controller.abort();
        throw new DOMException('Aborted', 'AbortError');
      });
    await expect(runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Create a box',
      tools: ['create_shape'],
      signal: controller.signal,
      fetcher: abortedFetcher,
      execute: () => ({ kind: 'json', value: { created: [2] } }),
    })).rejects.toThrow();
    expect(abortedFetcher).toHaveBeenCalledTimes(2);
  });

  it('excludes local source bytes from DeepSeek reference payloads', async () => {
    const fetcher = vi.fn<typeof fetch>()
      .mockResolvedValueOnce(stream([plan, { ...done, steps: 1 }]));
    await expect(runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Trace this cat',
      tools: ['trace_reference'],
      deepseek: {
        model: 'deepseek-flash',
        apiKey: 'test-key',
        references: [{ image: 'data:image/jpeg;base64,/9j/AA==', source: new Uint8Array([1, 2, 3, 4]) }],
      },
      signal: new AbortController().signal,
      fetcher,
      execute: () => ({ kind: 'json', value: {} }),
    })).rejects.toThrow();
    const sentBody = JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body)) as {
      references: Array<Record<string, unknown>>;
    };
    expect(sentBody.references).toEqual([{ image: 'data:image/jpeg;base64,/9j/AA==' }]);
    expect('source' in (sentBody.references[0] ?? {})).toBe(false);
  });

  it('forwards optional DeepSeek reasoningEffort and renderReview settings', async () => {
    const fetcher = vi.fn<typeof fetch>().mockResolvedValueOnce(stream([plan, call, result, done]))
      .mockResolvedValueOnce(new Response(null, { status: 204 }));
    await runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Create a neon button',
      tools: ['create_shape'],
      deepseek: {
        model: 'deepseek-flash',
        apiKey: 'test-key',
        references: [],
        reasoningEffort: 'high',
        renderReview: false,
        history: [{ role: 'user', text: 'Draw a fox' }, { role: 'assistant', text: 'Applied: fox.' }],
      },
      signal: new AbortController().signal,
      fetcher,
      execute: () => ({ kind: 'json', value: { created: [42] } }),
    });
    expect(JSON.parse(String(fetcher.mock.calls[0]?.[1]?.body))).toMatchObject({
      provider: 'deepseek',
      model: 'deepseek-flash',
      reasoningEffort: 'high',
      renderReview: false,
      history: [{ role: 'user', text: 'Draw a fox' }, { role: 'assistant', text: 'Applied: fox.' }],
    });
  });
});
