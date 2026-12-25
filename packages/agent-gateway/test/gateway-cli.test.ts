import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Server } from 'node:http';
import { createGateway } from '../src/gateway.js';
import type { CliAgent, CliLaunch } from '../src/cli-planner.js';
import { deepseekPolicyError, imageAllowed } from '../src/policy.js';
import { AgentSetup, type Runner } from '../src/setup.js';

const servers: Server[] = [];
const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';

async function listen(options: Parameters<typeof createGateway>[1]): Promise<string> {
  const server = createGateway(undefined, { logRun: () => {}, ...options });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  return `http://127.0.0.1:${address.port}`;
}

async function lines(response: Response): Promise<Array<Record<string, unknown>>> {
  return (await response.text()).trim().split('\n').map((line) => JSON.parse(line) as Record<string, unknown>);
}

const rpc = (url: string, message: unknown) => fetch(url, { method: 'POST',
  headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' }, body: JSON.stringify(message) });

afterEach(async () => {
  vi.unstubAllEnvs();
  await Promise.all(servers.splice(0).map((server) => new Promise((resolve) => { server.closeAllConnections(); server.close(resolve); })));
});

describe('local agent CLI runs', () => {
  it('runs a CLI agent whose tool calls reach the browser through the run MCP endpoint', async () => {
    const launches: CliLaunch[] = [];
    const replies: unknown[] = [];
    const agent: CliAgent = { label: 'Claude', run: async (launch) => {
      launches.push(launch);
      expect((await rpc(launch.mcpUrl, { jsonrpc: '2.0', method: 'notifications/initialized' })).status).toBe(202);
      const listed = await (await rpc(launch.mcpUrl, { jsonrpc: '2.0', id: 1, method: 'tools/list' })).json() as { result: { tools: Array<{ name: string }> } };
      expect(listed.result.tools.map(({ name }) => name)).toEqual(['create_shape', 'validate']);
      launch.onDelta({ channel: 'assistant', text: 'Drawing.' });
      launch.onUsage({ inputTokens: 10, outputTokens: 2, cachedTokens: 4, elapsedMs: 0 });
      replies.push(await (await rpc(launch.mcpUrl, { jsonrpc: '2.0', id: 2, method: 'tools/call',
        params: { name: 'create_shape', arguments: { kind: 'rect' } } })).json());
      replies.push(await (await rpc(launch.mcpUrl, { jsonrpc: '2.0', id: 3, method: 'tools/call',
        params: { name: 'validate', arguments: {} } })).json());
    } };
    const url = await listen({ cliAgent: (provider) => (provider === 'claude' ? agent : { label: 'x', run: async () => {} }) });
    const response = await fetch(`${url}/v1/agent/byok`, { method: 'POST', headers: { 'content-type': 'application/json', Origin: origin },
      body: JSON.stringify({ provider: 'claude', prompt: 'Draw a box', allowedTools: ['create_shape', 'validate'],
        history: [{ role: 'user', text: 'Hi' }] }) });
    expect(response.status).toBe(200);
    const reader = response.body!.getReader();
    const decoder = new TextDecoder();
    let buffered = '';
    const seen: Array<Record<string, unknown>> = [];
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffered += decoder.decode(value, { stream: true });
      let end: number;
      while ((end = buffered.indexOf('\n')) >= 0) {
        const event = JSON.parse(buffered.slice(0, end)) as Record<string, unknown>;
        buffered = buffered.slice(end + 1);
        seen.push(event);
        if (event.type === 'tool_call') {
          const result = event.name === 'validate' ? { kind: 'json', value: { valid: true } } : { kind: 'json', value: { created: [5] } };
          expect((await fetch(`${url}/v1/agent/runs/${String(event.runId)}/results`, { method: 'POST',
            headers: { 'content-type': 'application/json' }, body: JSON.stringify({ callId: event.callId, result }) })).status).toBe(204);
        }
      }
    }
    expect(seen.map(({ type, name, text }) => [type, name ?? text ?? ''])).toEqual([
      ['plan', 'Claude plan for: Draw a box'], ['delta', 'Drawing.'], ['usage', ''],
      ['tool_call', 'create_shape'], ['tool_result', ''], ['tool_call', 'validate'], ['tool_result', ''], ['done', ''],
    ]);
    expect(replies).toEqual([
      { jsonrpc: '2.0', id: 2, result: { content: [{ type: 'text', text: '{"kind":"json","value":{"created":[5]}}' }] } },
      { jsonrpc: '2.0', id: 3, result: { content: [{ type: 'text', text: '{"kind":"json","value":{"valid":true}}' }] } },
    ]);
    expect(launches[0]!.prompt).toBe('Earlier in this chat:\nUser: Hi\n\nDraw a box');
    expect(launches[0]!.instructions).toContain('Mandatory workflow before stopping');
    // The endpoint is gone with the run.
    expect((await rpc(launches[0]!.mcpUrl, { jsonrpc: '2.0', id: 4, method: 'tools/list' })).status).toBe(404);
  });

  it('keeps the run going when the agent asks for oversized previews, and names a size that fits', async () => {
    const errors: string[] = [];
    let fitted: unknown;
    const agent: CliAgent = { label: 'Claude', run: async (launch) => {
      const strip = async (width: number, height: number) => await (await rpc(launch.mcpUrl, { jsonrpc: '2.0', id: 1, method: 'tools/call',
        params: { name: 'render_strip', arguments: { count: 8, width, height } } })).json() as { result: { isError?: boolean; content: Array<{ text: string }> } };
      // One model turn can hold many calls, so all of them may be sent before the agent reads the first error.
      for (let call = 0; call < 6; call++) {
        const { result } = await strip(800, 600);
        expect(result.isError).toBe(true);
        errors.push(result.content[0]!.text);
      }
      const [, width, height] = /width (\d+), height (\d+)/.exec(errors[0]!)!;
      fitted = (await strip(Number(width), Number(height))).result.isError;
    } };
    const url = await listen({ cliAgent: () => agent });
    const response = await fetch(`${url}/v1/agent/byok`, { method: 'POST', headers: { 'content-type': 'application/json', Origin: origin },
      body: JSON.stringify({ provider: 'claude', prompt: 'Fix the ears', allowedTools: ['render_strip'] }) });
    const seen: Array<Record<string, unknown>> = [];
    let buffered = '';
    for await (const chunk of response.body!.pipeThrough(new TextDecoderStream())) {
      buffered += chunk;
      let end: number;
      while ((end = buffered.indexOf('\n')) >= 0) {
        const event = JSON.parse(buffered.slice(0, end)) as Record<string, unknown>;
        buffered = buffered.slice(end + 1);
        seen.push(event);
        if (event.type === 'tool_call') {
          await fetch(`${url}/v1/agent/runs/${String(event.runId)}/results`, { method: 'POST', headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ callId: event.callId, result: { kind: 'json', value: { ok: true } } }) });
        }
      }
    }
    expect(seen.at(-1)).toMatchObject({ type: 'done', steps: 1 });
    expect(seen.filter(({ type }) => type === 'tool_call')).toEqual([
      expect.objectContaining({ name: 'render_strip', args: { count: 8, width: 417, height: 313 } }),
    ]);
    expect(errors).toHaveLength(6);
    expect(fitted).toBeUndefined();
  });

  it('suggests a render size that the budget accepts, whatever was asked', () => {
    for (const count of [1, 2, 8, 16]) {
      for (const [width, height] of [[1025, 1024], [8192, 8192], [8192, 129], [1, 9000], [100_000, 1], [600, 1300]] as const) {
        const args = { count, width, height };
        const error = deepseekPolicyError(new Set(['render_strip']), { name: 'render_strip', args });
        if (imageAllowed('render_strip', args)) { expect(error).toBeNull(); continue; }
        const [, fitWidth, fitHeight] = /width (\d+), height (\d+)/.exec(error!.message)!;
        expect(imageAllowed('render_strip', { count, width: Number(fitWidth), height: Number(fitHeight) })).toBe(true);
      }
    }
    expect(deepseekPolicyError(new Set(['render_strip']), { name: 'render_strip', args: { count: 17, width: 10, height: 10 } })!.message)
      .toBe('Renders need a whole-number width and height of at least 1, and 1 to 16 frames.');
  });

  it('reports a CLI failure with its words, and refuses a key or a bad model for a CLI run', async () => {
    const url = await listen({ cliAgent: () => ({ label: 'ChatGPT', run: async () => {
      const { ProviderError } = await import('../src/providers.js');
      throw new ProviderError('cliFailed', 'Not logged in');
    } }) });
    const run = (body: Record<string, unknown>) => fetch(`${url}/v1/agent/byok`, { method: 'POST',
      headers: { 'content-type': 'application/json', Origin: origin }, body: JSON.stringify({ prompt: 'Draw', ...body }) });
    expect((await lines(await run({ provider: 'codex', model: 'gpt-6-astra' }))).at(-1)).toMatchObject({ type: 'error', code: 'cliFailed', detail: 'Not logged in' });
    expect((await run({ provider: 'codex', apiKey: 'sk-1' })).status).toBe(400);
    expect((await run({ provider: 'gemini', model: 'a b' })).status).toBe(400);
    expect((await run({ provider: 'claude', model: 'opus', effort: 'max; rm' })).status).toBe(400);
    expect((await fetch(`${url}/mcp/${'0'.repeat(48)}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' })).status).toBe(404);
  });

  it('reports the CLIs and starts install or sign-in only for the editor origin', async () => {
    const calls: string[] = [];
    const runner: Runner = async (command, args) => {
      calls.push([command, ...args].join(' '));
      if (command === '/bin/bash') return new Promise(() => {}); // an install still running
      return command === 'claude' && args[0] === '--version' ? { code: 0, output: '2.1.346 (Claude Code)' } : { code: 1, output: '' };
    };
    const url = await listen({ setup: new AgentSetup(runner, 'darwin') });
    expect((await fetch(`${url}/v1/agent/local`)).status).toBe(403);
    const status = await fetch(`${url}/v1/agent/local`, { headers: { Origin: origin } });
    expect(status.headers.get('access-control-allow-origin')).toBe(origin);
    expect((await status.json() as { agents: unknown[] }).agents[0]).toEqual({ provider: 'claude', installed: true, version: '2.1.346 (Claude Code)', loggedIn: false });
    expect((await fetch(`${url}/v1/agent/local`, { headers: { Origin: 'https://evil.example' } })).status).toBe(403);

    const start = (kind: string, provider: unknown, from?: string) => fetch(`${url}/v1/agent/local/${kind}`, { method: 'POST',
      headers: { 'content-type': 'application/json', ...(from ? { Origin: from } : {}) }, body: JSON.stringify({ provider }) });
    // The default origin is any Vite dev server's: installs need VBIE_AI_ORIGIN set on purpose.
    vi.stubEnv('VBIE_AI_ORIGIN', undefined);
    expect((await start('login', 'claude', 'http://localhost:5173')).status).toBe(403);
    vi.stubEnv('VBIE_AI_ORIGIN', origin);
    expect((await start('login', 'claude')).status).toBe(403);
    expect((await start('login', 'claude', 'https://evil.example')).status).toBe(403);
    expect((await start('login', 'rm -rf', origin)).status).toBe(400);
    expect((await start('install', 'gemini', origin)).status).toBe(202);
    expect((await start('login', 'gemini', origin)).status).toBe(409);
    expect((await start('update', 'gemini', origin)).status).toBe(409);
    expect((await start('upgrade', 'codex', origin)).status).toBe(404);
    expect(calls).toContain('/bin/bash -c curl -fsSL https://antigravity.google/cli/install.sh | bash');

    const preflight = await fetch(`${url}/v1/agent/local/login`, { method: 'OPTIONS',
      headers: { Origin: origin, 'Access-Control-Request-Private-Network': 'true' } });
    expect(preflight.headers.get('access-control-allow-private-network')).toBe('true');
  });
});
