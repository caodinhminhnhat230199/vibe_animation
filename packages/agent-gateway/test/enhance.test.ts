import { afterEach, describe, expect, it } from 'vitest';
import type { Server } from 'node:http';
import { cleanBrief, ENHANCE_INSTRUCTIONS, parseEnhance } from '../src/enhance.js';
import { createGateway } from '../src/gateway.js';
import type { CliAgent, CliLaunch } from '../src/cli-planner.js';
import { ProviderError } from '../src/providers.js';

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

/** `from: null` sends no Origin header. */
const enhance = (url: string, body: unknown, from: string | null = origin) => fetch(`${url}/v1/agent/enhance`, {
  method: 'POST', headers: { 'content-type': 'application/json', ...(from ? { Origin: from } : {}) }, body: JSON.stringify(body),
});

afterEach(async () => {
  await Promise.all(servers.splice(0).map((server) => new Promise((resolve) => { server.closeAllConnections(); server.close(resolve); })));
});

describe('prompt enhancement', () => {
  it('accepts a local or DeepSeek request and refuses anything else', () => {
    expect(parseEnhance({ provider: 'claude', model: 'claude-opus-5-5', effort: 'high', prompt: 'A bouncing ball', context: 'Artboard 400x400' }))
      .toEqual({ provider: 'claude', model: 'claude-opus-5-5', effort: 'high', prompt: 'A bouncing ball', context: 'Artboard 400x400' });
    expect(parseEnhance({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'sk-1', prompt: 'x' }))
      .toEqual({ provider: 'deepseek', model: 'deepseek-flash', apiKey: 'sk-1', prompt: 'x', context: '' });
    for (const bad of [
      { provider: 'mock', prompt: 'x' }, { provider: 'claude', prompt: ' ' }, { provider: 'claude', prompt: 'x'.repeat(8193) },
      { provider: 'claude', prompt: 'x', apiKey: 'sk' }, { provider: 'codex', prompt: 'x', model: '-rm' },
      { provider: 'codex', prompt: 'x', effort: 'max; rm' }, { provider: 'deepseek', prompt: 'x', model: 'deepseek-flash' },
      { provider: 'gemini', prompt: 'x', context: 'c'.repeat(2001) }, null,
    ]) {
      expect(parseEnhance(bad)).toBeNull();
    }
  });

  it('drops a code fence around the brief', () => {
    expect(cleanBrief('```markdown\n## Goal\n- A ball\n```')).toBe('## Goal\n- A ball');
    expect(cleanBrief('  ## Goal  ')).toBe('## Goal');
  });

  it('rewrites the prompt with the chosen CLI, which gets an MCP server with no tools', async () => {
    const launches: CliLaunch[] = [];
    const agent: CliAgent = { label: 'Claude', run: async (launch) => {
      launches.push(launch);
      const listed = await (await fetch(launch.mcpUrl, { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list' }) })).json() as { result: { tools: unknown[] } };
      expect(listed.result.tools).toEqual([]);
      launch.onDelta({ channel: 'reasoning', text: 'thinking' });
      launch.onDelta({ channel: 'assistant', text: '## Goal\n' });
      launch.onDelta({ channel: 'assistant', text: '- A ball that bounces' });
    } };
    const url = await listen({ cliAgent: () => agent });
    const response = await enhance(url, { provider: 'claude', model: 'claude-sonnet-5-5', effort: 'low', prompt: 'bóng nảy', context: 'Artboard 400×400' });
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ prompt: '## Goal\n- A ball that bounces' });
    expect(launches[0]).toMatchObject({ tools: [], instructions: ENHANCE_INSTRUCTIONS, model: 'claude-sonnet-5-5', effort: 'low',
      prompt: 'Context: Artboard 400×400\n\nRequest:\nbóng nảy' });
    // The endpoint is gone once the rewrite is done.
    expect((await fetch(launches[0]!.mcpUrl, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' })).status).toBe(404);
  });

  it('rewrites with DeepSeek through its Responses API', async () => {
    const sent: Array<Record<string, unknown>> = [];
    const providerFetch = async (_url: string | URL | Request, init?: RequestInit) => {
      sent.push(JSON.parse(String(init?.body)) as Record<string, unknown>);
      return Response.json({ status: 'completed', output: [{ type: 'message', role: 'assistant',
        content: [{ type: 'output_text', text: '## Goal\n- Spin' }] }] });
    };
    const url = await listen({ providerFetch });
    const response = await enhance(url, { provider: 'deepseek', model: 'deepseek-flash', apiKey: 'sk-1', prompt: 'spin it' });
    expect(await response.json()).toEqual({ prompt: '## Goal\n- Spin' });
    expect(sent[0]).toMatchObject({ model: 'deepseek-flash', instructions: ENHANCE_INSTRUCTIONS,
      input: [{ role: 'user', content: [{ type: 'input_text', text: 'Request:\nspin it' }] }] });
    expect(sent[0]).not.toHaveProperty('tools');
  });

  it('refuses other origins and bad requests, and reports a CLI failure in its own words', async () => {
    const url = await listen({ cliAgent: () => ({ label: 'ChatGPT', run: async () => { throw new ProviderError('cliFailed', 'Not logged in'); } }) });
    expect((await enhance(url, { provider: 'codex', prompt: 'x' }, 'https://evil.example')).status).toBe(403);
    expect((await enhance(url, { provider: 'codex', prompt: 'x' }, null)).status).toBe(403);
    expect((await enhance(url, { provider: 'mock', prompt: 'x' })).status).toBe(400);
    const failed = await enhance(url, { provider: 'codex', prompt: 'x' });
    expect(failed.status).toBe(502);
    expect(await failed.json()).toEqual({ error: 'cliFailed', detail: 'Not logged in' });
    const empty = await listen({ cliAgent: () => ({ label: 'Gemini', run: async () => {} }) });
    expect(await (await enhance(empty, { provider: 'gemini', prompt: 'x' })).json()).toEqual({ error: 'enhanceEmpty' });
  });
});
