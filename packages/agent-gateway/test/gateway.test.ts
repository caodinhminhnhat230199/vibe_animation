import { afterEach, describe, expect, it } from 'vitest';
import type { Server } from 'node:http';
import { request, type ClientRequest } from 'node:http';
import { createGateway } from '../src/gateway.js';
import type { Planner } from '../src/planner.js';

const servers: Server[] = [];

async function base(planner?: Planner): Promise<string> {
  const server = createGateway(planner);
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  return `http://127.0.0.1:${address.port}`;
}

async function* events(body: ReadableStream<Uint8Array>): AsyncGenerator<Record<string, unknown>> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let pending = '';
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      pending += decoder.decode(value, { stream: true });
      let end = pending.indexOf('\n');
      while (end >= 0) {
        yield JSON.parse(pending.slice(0, end)) as Record<string, unknown>;
        pending = pending.slice(end + 1);
        end = pending.indexOf('\n');
      }
    }
  } finally {
    reader.releaseLock();
  }
}

async function post(url: string, data: unknown): Promise<Response> {
  return fetch(url, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(data) });
}

afterEach(async () => {
  await Promise.all(servers.splice(0).map(async (server) => {
    server.closeAllConnections();
    await new Promise<void>((resolve) => server.close(() => resolve()));
  }));
});

describe('agent gateway HTTP tool loop', () => {
  it('streams a plan, waits for browser tool results, and completes without holding a document', async () => {
    const url = await base();
    expect((await fetch(`${url}/health`).then((r) => r.json()))).toEqual({ ok: true });
    const response = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Draw a box' });
    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toContain('application/x-ndjson');
    const stream = events(response.body!)[Symbol.asyncIterator]();
    const plan = (await stream.next()).value;
    expect(plan.type).toBe('plan');
    expect(typeof plan.runId).toBe('string');
    const call = (await stream.next()).value;
    expect(call).toMatchObject({ type: 'tool_call', name: 'create_shape', args: {
      parentId: 1, kind: 'rect', rect: [80, 80, 120, 80],
    } });
    expect((await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: call.callId, result: { kind: 'json', value: { created: [2] } },
    })).status).toBe(204);
    expect((await stream.next()).value).toMatchObject({ type: 'tool_result', callId: call.callId });
    const check = (await stream.next()).value;
    expect(check).toMatchObject({ type: 'tool_call', name: 'validate', args: {} });
    expect((await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: check.callId, result: { kind: 'json', value: { valid: true, issues: [] } },
    })).status).toBe(204);
    expect((await stream.next()).value).toMatchObject({ type: 'tool_result', callId: check.callId });
    expect((await stream.next()).value).toMatchObject({ type: 'done', runId: plan.runId, steps: 2 });
    expect((await stream.next()).done).toBe(true);
  });

  it('enforces request size and tool permission before a proposal', async () => {
    const url = await base();
    expect((await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'x'.repeat(65536) })).status).toBe(413);
    const response = await post(`${url}/v1/agent/run`, {
      provider: 'mock', prompt: 'Draw a box', allowedTools: ['validate'],
    });
    const stream = events(response.body!)[Symbol.asyncIterator]();
    expect((await stream.next()).value.type).toBe('plan');
    expect((await stream.next()).value).toMatchObject({ type: 'error', code: 'toolDenied' });
    expect((await stream.next()).done).toBe(true);
  });

  it('reserves run slots while request bodies are still arriving', async () => {
    const url = await base();
    const hanging: ClientRequest[] = [];
    try {
      for (let index = 0; index < 8; index++) {
        const client = request(`${url}/v1/agent/run`, { method: 'POST', headers: {
          'content-type': 'application/json', 'content-length': '100',
        } });
        client.on('error', () => {});
        client.write('{"provider":"mock"');
        hanging.push(client);
      }
      await new Promise<void>((resolve) => setTimeout(resolve, 50));
      const ninth = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Draw a box' });
      expect(ninth.status).toBe(429);
      await ninth.body?.cancel();
    } finally {
      hanging.forEach((client) => client.destroy());
    }
  });

  it('accepts a bounded image tool result larger than 1 MiB', async () => {
    const planner: Planner = {
      describe: () => 'Render a frame',
      next: async (_prompt, history) => history.length ? null :
        { name: 'render_frame', args: { width: 512, height: 512 } },
    };
    const url = await base(planner);
    const response = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Render' });
    const stream = events(response.body!)[Symbol.asyncIterator]();
    const plan = (await stream.next()).value;
    const call = (await stream.next()).value;
    const base64 = 'A'.repeat(1_100_000);
    const result = await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: call.callId, result: { kind: 'png', base64 },
    });
    expect(result.status).toBe(204);
    expect((await stream.next()).value).toMatchObject({ type: 'tool_result', callId: call.callId,
      result: { kind: 'png', base64Length: 1_100_000 } });
    expect((await stream.next()).value).toMatchObject({ type: 'done', steps: 1 });
  });
});
