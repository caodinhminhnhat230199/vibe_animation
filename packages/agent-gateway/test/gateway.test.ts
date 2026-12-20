import { afterEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import type { Server } from 'node:http';
import { request, type ClientRequest } from 'node:http';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { runAgent } from '../../../editor/src/core/agent-client.js';
import { createGateway, DEEPSEEK_PLANNER_TIMEOUT_MS, plannerDeadline, PLANNER_TURN_LIMIT, type RunLog } from '../src/gateway.js';
import type { Planner } from '../src/planner.js';
import { validPng } from '../src/png.js';

const servers: Server[] = [];

async function base(planner?: Planner, plannerTimeoutMs?: number,
  logRun?: (record: RunLog) => void): Promise<string> {
  const server = createGateway(planner, { plannerTimeoutMs, logRun });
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
  it('runs only the offline planner on the plain run endpoint', async () => {
    const url = await base();
    for (const provider of ['openai', '9router']) {
      const response = await post(`${url}/v1/agent/run`, { provider, prompt: 'Draw a box', toolDefinitions: [] });
      expect(response.status).toBe(400);
      expect(await response.json()).toEqual({ error: 'badRun' });
    }
  });

  it('admits state changing requests only from the configured browser origin or local tools', async () => {
    const url = await base();
    const send = (origin: string) => fetch(`${url}/v1/agent/run`, {
      method: 'POST', headers: { origin, 'content-type': 'application/json' }, body: '{}',
    });
    const blocked = await send('https://example.test');
    expect(blocked.status).toBe(403);
    expect(await blocked.json()).toEqual({ error: 'originDenied' });
    const allowed = await send(process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173');
    expect(allowed.status).toBe(400);
    expect(await allowed.json()).toEqual({ error: 'badRun' });
    const wrongType = await fetch(`${url}/v1/agent/run`, { method: 'POST', body: '{}' });
    expect(wrongType.status).toBe(415);
    expect(await wrongType.json()).toEqual({ error: 'jsonRequired' });
  });

  it('limits run admissions and logs only run metadata', async () => {
    const logs: unknown[] = [];
    const server = createGateway(undefined, { logRun: (record) => logs.push(record) });
    servers.push(server);
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    const url = `http://127.0.0.1:${address.port}`;
    const response = await post(`${url}/v1/agent/run`, {
      provider: 'mock', prompt: 'Draw a box private design brief', allowedTools: [],
    });
    const stream = events(response.body!)[Symbol.asyncIterator]();
    expect((await stream.next()).value.type).toBe('plan');
    expect((await stream.next()).value).toMatchObject({ type: 'error', code: 'toolDenied' });
    expect((await stream.next()).done).toBe(true);
    expect(logs).toHaveLength(1);
    expect(logs[0]).toMatchObject({ provider: 'mock', outcome: 'error', errorCode: 'toolDenied', steps: 0 });
    expect(JSON.stringify(logs)).not.toContain('private design brief');
    for (let index = 1; index < 60; index++) {
      const rejected = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: '' });
      expect(rejected.status).toBe(400);
    }
    const limited = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: '' });
    expect(limited.status).toBe(429);
    expect(await limited.json()).toEqual({ error: 'rateLimited' });
  });

  it('runs a 9Router model from the editor with the user\'s router settings', async () => {
    const requests: Array<{ url: string; body: Record<string, unknown>; auth?: string }> = [];
    const providerFetch = async (url: string | URL | Request, init?: RequestInit): Promise<Response> => {
      requests.push({ url: String(url), body: JSON.parse(String(init?.body)) as Record<string, unknown>,
        auth: (init?.headers as Record<string, string>).Authorization });
      const message = requests.length === 1
        ? { role: 'assistant', content: null, tool_calls: [{ id: 'r1', type: 'function',
          function: { name: 'create_shape', arguments: '{"kind":"rect"}' } }] }
        : { role: 'assistant', content: 'Done' };
      return new Response(JSON.stringify({ choices: [{ message, finish_reason: 'stop' }] }));
    };
    const server = createGateway(undefined, { providerFetch, logRun: () => {} });
    servers.push(server);
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    const url = `http://127.0.0.1:${address.port}`;
    const response = await fetch(`${url}/v1/agent/byok`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
      body: JSON.stringify({ provider: '9router', model: 'cc/claude-sonnet-4-5', apiKey: '', prompt: 'Draw a box',
        allowedTools: ['create_shape'] }),
    });
    expect(response.status).toBe(200);
    const stream = events(response.body!)[Symbol.asyncIterator]();
    const plan = (await stream.next()).value;
    expect(plan.text).toBe('Plan with 9router');
    const call = (await stream.next()).value;
    expect(call).toMatchObject({ type: 'tool_call', name: 'create_shape', args: { kind: 'rect' } });
    expect((await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: call.callId, result: { kind: 'json', value: { created: [2] } },
    })).status).toBe(204);
    expect((await stream.next()).value.type).toBe('tool_result');
    expect(requests.map(({ url: target }) => target)).toEqual(Array(requests.length).fill('http://localhost:20128/v1/chat/completions'));
    expect(requests[0]?.auth).toBeUndefined();
    expect(requests[0]?.body).toMatchObject({ model: 'cc/claude-sonnet-4-5' });
  });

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
    const summary = (await stream.next()).value;
    expect(summary).toMatchObject({ type: 'tool_call', name: 'get_document_summary' });
    expect((await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: summary.callId, result: { kind: 'json', value: { artboards: [{ id: 1, width: 400, height: 400 }] } },
    })).status).toBe(204);
    expect((await stream.next()).value).toMatchObject({ type: 'tool_result', callId: summary.callId });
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
    expect((await stream.next()).value).toMatchObject({ type: 'done', runId: plan.runId, steps: 3 });
    expect((await stream.next()).done).toBe(true);
  });

  it('streams the bundled font and finishes a Vietnamese text draft through HTTP', async () => {
    const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      core.begin();
      const url = await base(undefined, undefined, () => {});
      const response = await post(`${url}/v1/agent/run`, {
        provider: 'mock', prompt: 'Create a Vietnamese text banner “Chào buổi sáng”',
      });
      expect(response.status).toBe(200);
      const outcome = [];
      for await (const event of events(response.body!)) {
        if (event.type !== 'tool_call') { outcome.push(event); continue; }
        const result = core.callTool(event.name as string, event.args as Record<string, unknown>);
        const wireResult = result.kind === 'png'
          ? { kind: 'png', base64: Buffer.from(result.bytes).toString('base64') } : result;
        const reply = await post(`${url}/v1/agent/runs/${event.runId}/results`, { callId: event.callId, result: wireResult });
        expect(reply.status).toBe(204);
      }
      expect(outcome.at(-1)).toMatchObject({ type: 'done', steps: 7 });
      expect(core.fonts()).toMatchObject([{ byteLength: 171676 }]);
      const [text] = core.queryNodes({ typeName: 'Text' });
      expect(core.text(text!.id).runs).toMatchObject([{ text: 'Chào buổi sáng' }]);
      core.rollback();
      expect(core.fonts()).toEqual([]);
    } finally { core.free(); }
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

  it('rejects a concurrent upload for the same tool call and accepts the original result', async () => {
    const planner: Planner = {
      describe: () => 'Read',
      next: async (_prompt, history) => history.length ? null : { name: 'validate', args: {} },
    };
    const url = await base(planner);
    const response = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Validate' });
    const stream = events(response.body!);
    const plan = (await stream.next()).value;
    const call = (await stream.next()).value;
    const endpoint = `${url}/v1/agent/runs/${plan.runId}/results`;
    const result = { callId: call.callId, result: { kind: 'json', value: { valid: true } } };
    const body = JSON.stringify(result);
    const receiving = new Promise<void>((resolve) => servers.at(-1)!.once('request', () => resolve()));
    const original = request(endpoint, { method: 'POST', headers: {
      'content-type': 'application/json', 'content-length': Buffer.byteLength(body),
    } });
    const accepted = new Promise<number>((resolve) => {
      original.on('response', (reply) => { reply.resume(); resolve(reply.statusCode ?? 0); });
      original.on('error', () => resolve(0));
    });
    try {
      original.write(body.slice(0, 1));
      await receiving;
      const duplicate = await post(endpoint, result);
      expect(duplicate.status).toBe(409);
      expect(await duplicate.json()).toEqual({ error: 'resultInFlight' });
      original.end(body.slice(1));
      expect(await accepted).toBe(204);
      expect((await stream.next()).value.type).toBe('tool_result');
      expect((await stream.next()).value.type).toBe('done');
    } finally { original.destroy(); }
  });

  it('rejects render proposals above the gateway image pixel budget', async () => {
    const planner: Planner = {
      describe: () => 'Render',
      next: async (prompt, history) => history.length ? null :
        ({ name: 'render_frame', args: { width: prompt === 'At limit' ? 1024 : 1025, height: 1024 } }),
    };
    const url = await base(planner);
    const response = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Render' });
    const stream = events(response.body!)[Symbol.asyncIterator]();
    expect((await stream.next()).value.type).toBe('plan');
    expect((await stream.next()).value).toMatchObject({ type: 'error', code: 'imageBudget' });
    expect((await stream.next()).done).toBe(true);
    const boundary = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'At limit' });
    const allowed = events(boundary.body!)[Symbol.asyncIterator]();
    const plan = (await allowed.next()).value;
    const call = (await allowed.next()).value;
    expect(call).toMatchObject({ type: 'tool_call', args: { width: 1024, height: 1024 } });
    expect((await post(`${url}/v1/agent/runs/${plan.runId}/results`, {
      callId: call.callId, result: { kind: 'png', base64: 'AA==' },
    })).status).toBe(204);
    expect((await allowed.next()).value.type).toBe('tool_result');
    expect((await allowed.next()).value.type).toBe('done');
  });

  it('releases all run slots when planners never resolve', async () => {
    const planner: Planner = {
      describe: () => 'Waiting',
      next: async () => new Promise(() => {}),
    };
    const url = await base(planner, 30);
    const responses = await Promise.all(Array.from({ length: 8 }, () =>
      post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Wait' })));
    for (const response of responses) {
      const stream = events(response.body!)[Symbol.asyncIterator]();
      expect((await stream.next()).value.type).toBe('plan');
      expect((await stream.next()).value).toMatchObject({ type: 'error', code: 'plannerTimeout' });
    }
    const ninth = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Wait' });
    expect(ninth.status).toBe(200);
    await ninth.body?.cancel();
  });

  it('aborts a planner when the browser closes its stream', async () => {
    let aborted = false;
    const logs: RunLog[] = [];
    const planner: Planner = {
      describe: () => 'Waiting',
      next: async (_prompt, _history, signal) => new Promise((resolve) => {
        signal.addEventListener('abort', () => { aborted = true; resolve(null); }, { once: true });
      }),
    };
    const url = await base(planner, 1000, (record) => logs.push(record));
    const response = await post(`${url}/v1/agent/run`, { provider: 'mock', prompt: 'Wait' });
    const reader = response.body!.getReader();
    expect(new TextDecoder().decode((await reader.read()).value)).toContain('"type":"plan"');
    await reader.cancel();
    for (let attempt = 0; attempt < 20 && !aborted; attempt++) {
      await new Promise<void>((resolve) => setTimeout(resolve, 10));
    }
    expect(aborted).toBe(true);
    for (let attempt = 0; attempt < 20 && logs.length === 0; attempt++) {
      await new Promise<void>((resolve) => setTimeout(resolve, 10));
    }
    expect(logs).toHaveLength(1);
    expect(logs[0]).toMatchObject({ outcome: 'cancelled', steps: 0 });
  });
});

it('accepts DeepSeek only from the local editor and passes an inline reference to the API', async () => {
  const outbound: RequestInit[] = [];
  const server = createGateway(undefined, {
    providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
    providerFetch: async (_url, init) => {
      if (init) outbound.push(init);
      return new Response(JSON.stringify({ output: [] }));
    },
    logRun: () => {},
  });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}/v1/agent/deepseek`;
  const input = { provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', prompt: 'Animate this',
    references: [{ image: 'data:image/jpeg;base64,/9j/AA==' }] };
  expect((await post(url, input)).status).toBe(403);
  const browser = (body: unknown) => fetch(url, { method: 'POST', body: JSON.stringify(body),
    headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' } });
  expect((await browser({ ...input, model: 'deepseek-v4-pro' })).status).toBe(400);
  expect((await browser({ ...input, references: [{ image: 'https://example.invalid/a.jpg' }] })).status).toBe(400);
  const response = await browser(input);
  expect(response.status).toBe(200);
  const events = await response.text();
  expect(events).toContain('"type":"done"');
  expect(events).not.toContain('test-key');
  expect(outbound).toHaveLength(1);
  expect(outbound[0]?.headers).toMatchObject({ Authorization: 'Bearer test-key' });
  expect(outbound[0]?.body).toContain('/9j/AA==');
  expect(outbound[0]?.body).not.toContain('test-key');
});

it('uses a resized WASM render to request a correction to an imported SVG draft', async () => {
  const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
  const core = await EditorCore.create(readFileSync(wasm));
  const replies = [
    ['import_svg', { name: 'Cat', svg: '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="16"/></svg>' }],
    ['render_frame', { width: 640, height: 480 }],
    ['set_property', { id: 2, key: 'x', value: 90 }],
    ['validate', {}],
  ] as const;
  const requests: Array<{ input: unknown[]; reasoning: unknown }> = [];
  function draftPng(request: { input: unknown[] } | undefined) {
    const output = request?.input.find((item) =>
      (item as { type?: string; call_id?: string }).type === 'function_call_output'
      && (item as { call_id?: string }).call_id === 'c2') as { output?: Array<{ image_url?: string }> } | undefined;
    return output?.output?.[1]?.image_url?.split(',')[1] ?? '';
  }
  const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
  const server = createGateway(undefined, {
    providerEnv: { VBIE_AI_LIVE_ENABLED: '1', VBIE_DEEPSEEK_REASONING_EFFORT: 'low' },
    providerFetch: async (_url, init) => {
      const reply = replies[requests.length];
      requests.push(JSON.parse(String(init?.body)));
      const sawPreview = requests.length !== 3 || validPng(draftPng(requests[2]));
      return new Response(JSON.stringify({ output: reply && sawPreview ? [{
        type: 'function_call', call_id: `c${requests.length}`, name: reply[0], arguments: JSON.stringify(reply[1]),
      }] : [] }));
    },
    logRun: () => {},
  });
  servers.push(server);
  try {
    core.begin();
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    await runAgent({
      url: `http://127.0.0.1:${address.port}`, prompt: 'Create a cat and check the layout',
      tools: core.toolDefinitions().map(({ name }) => name),
      deepseek: { model: 'deepseek-flash', apiKey: 'test-key', references: [] },
      signal: new AbortController().signal, execute: (name, args) => core.callTool(name, args),
      fetcher: (url, init) => {
        const headers = new Headers(init?.headers);
        headers.set('Origin', origin);
        return fetch(url, { ...init, headers });
      },
    });
    const png = draftPng(requests[2]);
    expect(validPng(png)).toBe(true);
    const bytes = Buffer.from(png, 'base64');
    expect([bytes.readUInt32BE(16), bytes.readUInt32BE(20)]).toEqual([418, 313]);
    expect(requests[0]?.reasoning).toEqual({ effort: 'low' });
    const [cat] = core.queryNodes({ nameContains: 'Cat' });
    expect(cat?.bounds?.[0]).toBeCloseTo(94);
    expect(core.validate().valid).toBe(true);
    core.commit();
    expect(core.undo()).toBe(true);
    expect(core.tree()?.children).toHaveLength(0);
  } finally {
    core.free();
  }
});

it('recovers a DeepSeek run through real WASM after Shape height rejection and skipped stale calls', async () => {
  const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
  const core = await EditorCore.create(readFileSync(wasm));
  const turns: Array<Record<string, unknown>> = [];
  const server = createGateway(undefined, {
    providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
    providerFetch: async (_url, init) => {
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      turns.push(body);
      const step = turns.length;
      if (step === 1) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'c1', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[20,20,120,40]}' },
        ] }));
      }
      if (step === 2) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'c2', name: 'set_property', arguments: '{"id":2,"key":"height","value":80}' },
          { type: 'function_call', call_id: 'c3', name: 'validate', arguments: '{}' },
        ] }));
      }
      if (step === 3) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'c4', name: 'apply_commands', arguments: JSON.stringify({
            commands: [
              { op: 'setSize', ids: [2], height: 80 },
              { op: 'addAnimation', name: 'Glow', duration: 1 },
            ],
          }) },
          { type: 'function_call', call_id: 'c5', name: 'validate', arguments: '{}' },
        ] }));
      }
      return new Response(JSON.stringify({ output: [] }));
    },
    logRun: () => {},
  });
  servers.push(server);
  try {
    core.begin();
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    const url = `http://127.0.0.1:${address.port}`;
    const response = await fetch(`${url}/v1/agent/deepseek`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
      body: JSON.stringify({
        provider: 'deepseek',
        model: 'deepseek-flash',
        apiKey: 'test-key',
        prompt: 'Create a glowing button',
        renderReview: false,
        references: [{ image: 'data:image/jpeg;base64,/9j/AA==' }],
      }),
    });
    expect(response.status).toBe(200);
    const outcome = [];
    for await (const event of events(response.body!)) {
      if (event.type !== 'tool_call') { outcome.push(event); continue; }
      let wireResult: unknown;
      try {
        const result = core.callTool(event.name as string, event.args as Record<string, unknown>);
        wireResult = result.kind === 'png'
          ? { kind: 'png', base64: Buffer.from(result.bytes).toString('base64') } : result;
      } catch (error) {
        wireResult = { kind: 'json', value: { error: { code: 'badCommand', message: error instanceof Error ? error.message : String(error) } } };
      }
      const reply = await post(`${url}/v1/agent/runs/${event.runId}/results`, { callId: event.callId, result: wireResult });
      expect(reply.status).toBe(204);
    }
    expect(outcome.at(-1)).toMatchObject({ type: 'done', steps: 4 });
    expect(turns).toHaveLength(4);
    expect(turns[2]?.input).toEqual(expect.arrayContaining([
      expect.objectContaining({ type: 'function_call_output', call_id: 'c2', output: expect.stringContaining('Shape has no property') }),
      expect.objectContaining({ type: 'function_call_output', call_id: 'c3', output: expect.stringContaining('"skipped"') }),
    ]));
    expect(core.validate().valid).toBe(true);
    expect(core.animations().map(({ name }) => name)).toEqual(['Glow']);
    core.commit();
    expect(core.undo()).toBe(true);
    expect(core.animations()).toEqual([]);
  } finally {
    core.free();
  }
});

it('finishes DeepSeek cleanly when validate succeeds on the final step and flags stepLimitReached otherwise', async () => {
  const runCase = async (calls: Array<{ call_id: string; name: string; arguments: string }>, results: unknown[], draftChecklist = false) => {
    let turn = 0;
    const server = createGateway(undefined, {
      providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
      deepseekStepLimit: 2,
      providerFetch: async () => new Response(JSON.stringify({
        output: turn < calls.length ? [{ type: 'function_call', ...calls[turn++]! }] : [],
      })),
      logRun: () => {},
    });
    servers.push(server);
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    const url = `http://127.0.0.1:${address.port}`;
    const response = await fetch(`${url}/v1/agent/deepseek`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
      body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', prompt: 'Build', draftChecklist }),
    });
    const out: Record<string, unknown>[] = [];
    let index = 0;
    for await (const item of events(response.body!)) {
      if (item.type !== 'tool_call') { out.push(item); continue; }
      const reply = await post(`${url}/v1/agent/runs/${item.runId}/results`, {
        callId: item.callId, result: results[index++],
      });
      expect(reply.status).toBe(204);
    }
    return out;
  };

  const validated = await runCase(
    [
      { call_id: 'a1', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[0,0,50,50]}' },
      { call_id: 'a2', name: 'validate', arguments: '{}' },
    ],
    [{ kind: 'json', value: { created: [2] } }, { kind: 'json', value: { valid: true, issues: [] } }],
  );
  const validatedLast = validated.at(-1);
  expect(validatedLast).toMatchObject({ type: 'done', steps: 2 });
  expect(validatedLast).not.toHaveProperty('stepLimitReached');

  const hitLimit = await runCase(
    [
      { call_id: 'b1', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[0,0,50,50]}' },
      { call_id: 'b2', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[10,10,50,50]}' },
    ],
    [{ kind: 'json', value: { created: [2] } }, { kind: 'json', value: { created: [3] } }],
  );
  expect(hitLimit.at(-1)).toMatchObject({ type: 'done', steps: 2, stepLimitReached: true });

  const checklistRun = await runCase([
    { call_id: 'p1', name: 'plan_draft', arguments: '{"parts":"Body","timeline":"Static","states":"None","checks":["Has a body"]}' },
    { call_id: 'p2', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[0,0,50,50]}' },
    { call_id: 'p3', name: 'validate', arguments: '{}' },
    { call_id: 'p4', name: 'review_draft', arguments: '{"results":["met"]}' },
  ], [{ kind: 'json', value: { created: [2] } }, { kind: 'json', value: { valid: true } }], true);
  expect(checklistRun.filter(({ type }) => type === 'checklist').map(({ checklist }) => checklist)).toEqual([
    { parts: 'Body', timeline: 'Static', states: 'None', checks: [{ label: 'Has a body', status: 'pending' }] },
    { parts: 'Body', timeline: 'Static', states: 'None', checks: [{ label: 'Has a body', status: 'met' }] },
  ]);
  expect(checklistRun.at(-1)).toMatchObject({ type: 'done', steps: 2 });
  expect(checklistRun.at(-1)).not.toHaveProperty('stepLimitReached');

});

it('recovers DeepSeek runs from disallowed duplicate, unknown tool, and imageBudget without dispatching them to the browser', async () => {
  const turns: Array<Record<string, unknown>> = [];
  const logs: RunLog[] = [];
  const server = createGateway(undefined, {
    providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
    providerFetch: async (_url, init) => {
      const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
      turns.push(body);
      const step = turns.length;
      if (step === 1) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'ok1', name: 'create_shape', arguments: '{"parentId":1,"kind":"rect","rect":[0,0,40,40]}' },
        ] }));
      }
      if (step === 2) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'dup1', name: 'apply_commands', arguments: '{"commands":[{"op":"duplicate","ids":[2]}]}' },
          { type: 'function_call', call_id: 'sib1', name: 'validate', arguments: '{}' },
        ] }));
      }
      if (step === 3) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'unk1', name: 'delete_shape', arguments: '{"id":2}' },
        ] }));
      }
      if (step === 4) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'img1', name: 'render_frame', arguments: '{"width":2000,"height":2000}' },
        ] }));
      }
      if (step === 5) {
        return new Response(JSON.stringify({ output: [
          { type: 'function_call', call_id: 'ok2', name: 'validate', arguments: '{}' },
        ] }));
      }
      return new Response(JSON.stringify({ output: [] }));
    },
    logRun: (record) => logs.push(record),
  });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}`;
  const response = await fetch(`${url}/v1/agent/deepseek`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
    body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', prompt: 'Build' }),
  });
  expect(response.status).toBe(200);
  const dispatched: string[] = [];
  const outcome: Record<string, unknown>[] = [];
  for await (const item of events(response.body!)) {
    if (item.type !== 'tool_call') { outcome.push(item); continue; }
    dispatched.push(String(item.name));
    const reply = await post(`${url}/v1/agent/runs/${item.runId}/results`, {
      callId: item.callId,
      result: item.name === 'validate' ? { kind: 'json', value: { valid: true, issues: [] } } : { kind: 'json', value: { created: [2] } },
    });
    expect(reply.status).toBe(204);
    expect(reply.headers.get('connection')).toBe('close');
  }
  expect(dispatched).toEqual(['create_shape', 'validate']);
  expect(outcome.at(-1)).toMatchObject({ type: 'done', steps: 2 });
  expect(logs).toHaveLength(1);
  expect(logs[0]).toMatchObject({ outcome: 'done', steps: 2 });
  expect(turns[2]?.input).toEqual(expect.arrayContaining([
    expect.objectContaining({ type: 'function_call_output', call_id: 'dup1', output: expect.stringContaining('"toolDenied"') }),
    expect.objectContaining({ type: 'function_call_output', call_id: 'sib1', output: expect.stringContaining('"skipped"') }),
  ]));
  expect(turns[3]?.input).toEqual(expect.arrayContaining([
    expect.objectContaining({ type: 'function_call_output', call_id: 'unk1', output: expect.stringContaining('"toolDenied"') }),
  ]));
  expect(turns[4]?.input).toEqual(expect.arrayContaining([
    expect.objectContaining({ type: 'function_call_output', call_id: 'img1', output: expect.stringContaining('"imageBudget"') }),
  ]));
});

it('fails closed on repeated DeepSeek policy denials or empty allowedTools', async () => {
  let turn = 0;
  const server = createGateway(undefined, {
    providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
    providerFetch: async () => {
      turn++;
      return new Response(JSON.stringify({ output: [
        { type: 'function_call', call_id: `bad_${turn}`, name: 'delete_shape', arguments: '{"id":2}' },
      ] }));
    },
    logRun: () => {},
  });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}/v1/agent/deepseek`;
  const repeated = await fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
    body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', prompt: 'Repeat denial' }),
  });
  const repeatedEvents: Record<string, unknown>[] = [];
  for await (const item of events(repeated.body!)) repeatedEvents.push(item);
  expect(repeatedEvents.some((item) => item.type === 'tool_call')).toBe(false);
  expect(repeatedEvents.at(-1)).toMatchObject({ type: 'error', code: 'toolDenied' });
  expect(turn).toBe(4);

  turn = 0;
  const emptyAllowed = await fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173' },
    body: JSON.stringify({
      provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', prompt: 'No tools', allowedTools: [],
    }),
  });
  const emptyEvents: Record<string, unknown>[] = [];
  for await (const item of events(emptyAllowed.body!)) emptyEvents.push(item);
  expect(emptyEvents.some((item) => item.type === 'tool_call')).toBe(false);
  expect(emptyEvents.at(-1)).toMatchObject({ type: 'error', code: 'toolDenied' });
  expect(turn).toBe(1);
});

it('uses a 180s DeepSeek per-turn planner timeout', () => {
  expect(DEEPSEEK_PLANNER_TIMEOUT_MS).toBe(180_000);
});

it('keeps a streaming planner turn alive until it goes idle or reaches the turn limit', async () => {
  vi.useFakeTimers();
  try {
    let active: number | undefined;
    let timedOut = 0;
    const settle = (promise: Promise<never>) => promise.catch((error: Error) => error.message);
    // Streaming every 50 ms keeps a 100 ms idle limit open until 3 x 100 ms in all.
    const busy = plannerDeadline(100, () => active, () => { timedOut++; });
    const busyResult = settle(busy.promise);
    for (let t = 50; t < 300; t += 50) {
      await vi.advanceTimersByTimeAsync(50);
      active = Date.now();
    }
    expect(timedOut).toBe(0);
    await vi.advanceTimersByTimeAsync(50);
    expect(await busyResult).toBe('plannerTimeout');
    expect(timedOut).toBe(1);
    expect(PLANNER_TURN_LIMIT).toBe(3);

    // Silence for the idle limit ends the turn even after some activity.
    active = undefined;
    const quiet = plannerDeadline(100, () => active, () => { timedOut++; });
    const quietResult = settle(quiet.promise);
    await vi.advanceTimersByTimeAsync(60);
    active = Date.now();
    await vi.advanceTimersByTimeAsync(99);
    expect(timedOut).toBe(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(await quietResult).toBe('plannerTimeout');
    quiet.clear();
  } finally {
    vi.useRealTimers();
  }
});

it('reports agent status and allows BYOK DeepSeek by default while respecting VBIE_AI_LIVE_ENABLED=0', async () => {
  const listen = async (providerEnv: Record<string, string | undefined>, calls: Array<Record<string, unknown>>) => {
    const server = createGateway(undefined, {
      providerEnv,
      providerFetch: async (url, init) => {
        calls.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
        return new Response(JSON.stringify(String(url).endsWith('/chat/completions')
          ? { choices: [{ message: { role: 'assistant', content: '' }, finish_reason: 'stop' }] } : { output: [] }));
      },
      logRun: () => {},
    });
    servers.push(server);
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address();
    if (!address || typeof address === 'string') throw new Error('missing TCP address');
    return `http://127.0.0.1:${address.port}`;
  };

  const defaultCalls: Array<Record<string, unknown>> = [];
  const defaultUrl = await listen({ VBIE_AI_DRAFT_REVIEW_LIMIT: '3' }, defaultCalls);
  const providers = ['deepseek', '9router'];
  expect(await fetch(`${defaultUrl}/v1/agent/status`).then((r) => r.json())).toEqual({
    ok: true, deepseekEnabled: true, byokEnabled: true, byokProviders: providers, serverLiveEnabled: false,
  });
  const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
  const defaultRun = await fetch(`${defaultUrl}/v1/agent/deepseek`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'user-key', prompt: 'Animate' }),
  });
  expect(defaultRun.status).toBe(200);
  expect(defaultCalls).toHaveLength(1);

  // The BYOK endpoint sends references to a model behind 9Router as chat image parts.
  const image = 'data:image/jpeg;base64,/9j/2Q==';
  const byokRun = await fetch(`${defaultUrl}/v1/agent/byok`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({
      provider: '9router', model: 'cc/claude-sonnet-4-5', apiKey: '', prompt: 'Animate', references: [{ image }], renderReview: true,
    }),
  });
  expect(byokRun.status).toBe(200);
  await byokRun.text();
  const messages = defaultCalls[1]?.messages as Array<{ role: string; content: unknown }>;
  expect(messages[1]).toEqual({ role: 'user', content: [
    { type: 'text', text: 'Animate' },
    { type: 'text', text: 'Reference image (index 0)' },
    { type: 'image_url', image_url: { url: image } },
  ] });
  expect(messages[0]?.content).toContain('Up to 3 render results include an image');

  const ssrfBlocked = await fetch(`${defaultUrl}/v1/agent/byok`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({
      provider: '9router', model: 'cc/claude-sonnet-4-5', apiKey: '',
      baseUrl: 'http://169.254.169.254/latest', prompt: 'Animate',
    }),
  });
  expect(ssrfBlocked.status).toBe(400);
  expect(await ssrfBlocked.json()).toEqual({ error: 'badByokSettings' });

  const disabledUrl = await listen({ VBIE_AI_LIVE_ENABLED: '0' }, []);
  expect(await fetch(`${disabledUrl}/v1/agent/status`).then((r) => r.json())).toEqual({
    ok: true, deepseekEnabled: false, byokEnabled: false, byokProviders: providers, serverLiveEnabled: false,
  });
  const blocked = await fetch(`${disabledUrl}/v1/agent/deepseek`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'user-key', prompt: 'Animate' }),
  });
  expect(blocked.status).toBe(403);
  expect(await blocked.json()).toEqual({ error: 'liveDisabled' });

  const liveUrl = await listen({ VBIE_AI_LIVE_ENABLED: '1' }, []);
  expect(await fetch(`${liveUrl}/v1/agent/status`).then((r) => r.json())).toEqual({
    ok: true, deepseekEnabled: true, byokEnabled: true, byokProviders: providers, serverLiveEnabled: true,
  });
});

it('forwards request-level DeepSeek reasoningEffort and renderReview and rejects invalid settings', async () => {
  const requests: Array<{ instructions: string; reasoning: unknown; input: unknown[] }> = [];
  const server = createGateway(undefined, {
    providerEnv: { VBIE_DEEPSEEK_REASONING_EFFORT: 'high' },
    providerFetch: async (_url, init) => {
      const body = JSON.parse(String(init?.body)) as { instructions: string; reasoning: unknown; input: unknown[] };
      requests.push(body);
      if (requests.length === 1) {
        return new Response(JSON.stringify({
          output: [{ type: 'function_call', call_id: 'r1', name: 'render_frame', arguments: '{"width":64,"height":64}' }],
        }));
      }
      return new Response(JSON.stringify({ output: [] }));
    },
    logRun: () => {},
  });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}/v1/agent/deepseek`;
  const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
  const send = (body: Record<string, unknown>) => fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({ provider: 'deepseek', apiKey: 'user-key', prompt: 'Draw', ...body }),
  });

  for (const invalidBody of [
    { model: 'deepseek-flash', reasoningEffort: 'extreme' },
    { model: 'deepseek-flash', renderReview: 'yes' },
    { model: 'deepseek-v4-pro', renderReview: true },
  ]) {
    const rejected = await send(invalidBody);
    expect(rejected.status).toBe(400);
    expect(await rejected.json()).toEqual({ error: 'badDeepSeekSettings' });
  }

  const response = await send({ model: 'deepseek-flash', reasoningEffort: 'none', renderReview: false });
  expect(response.status).toBe(200);
  for await (const event of events(response.body!)) {
    if (event.type !== 'tool_call') continue;
    const upload = await post(`http://127.0.0.1:${address.port}/v1/agent/runs/${event.runId}/results`, {
      callId: event.callId,
      result: { kind: 'png', base64: Buffer.from('fake-png').toString('base64') },
    });
    expect(upload.status).toBe(204);
  }
  expect(requests).toHaveLength(2);
  expect(requests[0]?.reasoning).toEqual({ effort: 'none' });
  expect(requests[0]?.instructions).not.toContain('Before final validation, review the draft');
  expect(requests[1]?.input).toContainEqual(
    expect.objectContaining({ type: 'function_call_output', call_id: 'r1', output: '{"kind":"png","base64Length":12}' }),
  );
  expect(JSON.stringify(requests[1]?.input)).not.toContain('input_image');

  // A long brief gets at least low effort even when the user picked none.
  const long = await send({ model: 'deepseek-flash', reasoningEffort: 'none', renderReview: false, prompt: 'x'.repeat(2000) });
  expect(long.status).toBe(200);
  for await (const event of events(long.body!)) void event;
  expect(requests[2]?.reasoning).toEqual({ effort: 'low' });
});

it('validates optional DeepSeek multi-turn conversation history', async () => {
  const server = createGateway(undefined, {
    providerEnv: {},
    providerFetch: async () => new Response(JSON.stringify({ output: [] })),
    logRun: () => {},
  });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}/v1/agent/deepseek`;
  const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
  const send = (history: unknown) => fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json', Origin: origin },
    body: JSON.stringify({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'user-key', prompt: 'Next', history }),
  });

  for (const bad of [
    'not-an-array',
    [{ role: 'system', text: 'bad role' }],
    [{ role: 'user', text: '   ' }],
    Array.from({ length: 13 }, (_, i) => ({ role: 'user', text: `msg ${i}` })),
  ]) {
    const rejected = await send(bad);
    expect(rejected.status).toBe(400);
    expect(await rejected.json()).toEqual({ error: 'badDeepSeekSettings' });
  }

  const ok = await send([{ role: 'user', text: 'First prompt' }, { role: 'assistant', text: 'Applied: imported fox.' }]);
  expect(ok.status).toBe(200);
});

it('lists the models a local 9Router offers for the editor picker', async () => {
  const seen: Array<{ url: string; auth?: string }> = [];
  let reply: () => Response = () => new Response(JSON.stringify({ object: 'list', data: [
    { id: 'cc/claude-sonnet-4-5' }, { id: 'glm/glm-5.1' }, { id: 'cc/claude-sonnet-4-5' }, { id: 'bad id!' }, { nope: 1 },
  ] }));
  const server = createGateway(undefined, { logRun: () => {}, providerFetch: async (url, init) => {
    seen.push({ url: String(url), auth: (init?.headers as Record<string, string>).Authorization });
    return reply();
  } });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
  const list = (data: unknown, from = origin) => fetch(`http://127.0.0.1:${address.port}/v1/agent/9router/models`, {
    method: 'POST', headers: { 'content-type': 'application/json', Origin: from }, body: JSON.stringify(data),
  });

  const ok = await list({});
  expect(ok.status).toBe(200);
  expect(await ok.json()).toEqual({ models: ['cc/claude-sonnet-4-5', 'glm/glm-5.1'] });
  expect(seen[0]).toEqual({ url: 'http://localhost:20128/v1/models', auth: undefined });

  await list({ baseUrl: 'http://127.0.0.1:20999/v1', apiKey: 'router-key' });
  expect(seen[1]).toEqual({ url: 'http://127.0.0.1:20999/v1/models', auth: 'Bearer router-key' });

  expect((await list({ baseUrl: 'http://169.254.169.254/v1' })).status).toBe(400);
  expect((await list({}, 'https://example.test')).status).toBe(403);
  reply = () => new Response('{}', { status: 401 });
  const denied = await list({});
  expect(denied.status).toBe(502);
  expect(await denied.json()).toEqual({ error: 'routerHttp401' });
  reply = () => { throw new TypeError('fetch failed'); };
  expect(await (await list({})).json()).toEqual({ error: 'routerUnavailable' });
});
