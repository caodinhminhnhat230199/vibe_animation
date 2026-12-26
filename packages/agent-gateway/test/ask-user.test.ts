import type { Server } from 'node:http';
import { afterEach, describe, expect, it } from 'vitest';
import { askRefusal } from '../src/ask-user.js';
import type { CliAgent } from '../src/cli-planner.js';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { READ_TOOLS } from '../src/draft-checklist.js';
import { createGateway } from '../src/gateway.js';
import { EDIT_TOOL_NAMES } from '../src/providers.js';
import { savedMotions } from '../src/saved-motion.js';
import { AgentSetup } from '../src/setup.js';

const origin = process.env.VBIE_AI_ORIGIN ?? 'http://localhost:5173';
const servers: Server[] = [];
afterEach(async () => {
  await Promise.all(servers.splice(0).map((server) => new Promise((resolve) => { server.closeAllConnections(); server.close(resolve); })));
});

type Event = Record<string, unknown>;
const headers = { 'content-type': 'application/json', Origin: origin };
const ok = { kind: 'json', value: { valid: true } };

/** Runs one prompt; `answer` is what the user replies to every question. */
async function run(options: Parameters<typeof createGateway>[1], path: string, body: Event, answer: string | null = 'Pixel art') {
  const server = createGateway(undefined, { logRun: () => {}, providerEnv: {}, ...options });
  servers.push(server);
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('missing TCP address');
  const url = `http://127.0.0.1:${address.port}`;
  const response = await fetch(`${url}/v1/agent/${path}`, { method: 'POST', headers, body: JSON.stringify({ prompt: 'Draw a cat', ...body }) });
  expect(response.status).toBe(200);
  const events: Event[] = [];
  let buffered = '';
  const decoder = new TextDecoder();
  for await (const chunk of response.body!) {
    buffered += decoder.decode(chunk as Uint8Array, { stream: true });
    let end: number;
    while ((end = buffered.indexOf('\n')) >= 0) {
      const event = JSON.parse(buffered.slice(0, end)) as Event;
      buffered = buffered.slice(end + 1);
      events.push(event);
      if (event.type !== 'tool_call') continue;
      const result = event.name === 'ask_user' ? { kind: 'json', value: { answer } } : ok;
      const reply = await fetch(`${url}/v1/agent/runs/${String(event.runId)}/results`, {
        method: 'POST', headers, body: JSON.stringify({ callId: event.callId, result }) });
      expect(reply.status).toBe(204);
    }
  }
  return events;
}

const call = (name: string, args: unknown, id = name) => ({ output: [{ type: 'function_call', call_id: id, name, arguments: JSON.stringify(args) }] });
const words = (text: string) => ({ output: [{ type: 'message', content: [{ type: 'output_text', text }] }] });
const plan = call('plan_draft', { parts: 'Cat', timeline: 'Idle', states: 'Static', checks: ['A cat'] });

/** A DeepSeek run whose turns are `replies`; also returns what each request carried. */
async function deepseek(replies: unknown[], body: Event = {}) {
  const requests: Array<{ instructions: string; tools: Array<{ name: string }>; input: unknown }> = [];
  const events = await run({ providerFetch: async (_url, init) => {
    requests.push(JSON.parse(String(init?.body)) as (typeof requests)[number]);
    return Response.json(replies.shift() ?? { output: [] });
  } }, 'deepseek', { provider: 'deepseek', model: 'deepseek-flash', apiKey: 'test-key', askUser: true, draftChecklist: true, ...body });
  return { events, requests };
}
const names = (events: Event[]) => events.filter(({ type }) => type === 'tool_call').map(({ name }) => name);

describe('ask_user', () => {
  it('puts a question to the user before planning and gives the model the answer', async () => {
    const question = { question: 'Which style?', options: ['Pixel art', 'Hand-drawn'] };
    const { events, requests } = await deepseek([
      call('ask_user', question), plan, call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] }), { output: [] },
    ]);
    expect(names(events)).toEqual(['ask_user', 'create_shape', 'validate']);
    expect(events.find(({ name }) => name === 'ask_user')).toMatchObject({ args: question });
    expect(requests[1]!.input).toContainEqual({ type: 'function_call_output', call_id: 'ask_user', output: '{"kind":"json","value":{"answer":"Pixel art"}}' });
    expect(requests[0]!.instructions).toContain('CONVERSATION');
    expect(events.at(-1)).toMatchObject({ type: 'done', steps: 3 });
  });

  it('is offered only to an editor that can show questions', async () => {
    const { events, requests } = await deepseek([
      call('ask_user', { question: 'Which style?' }), plan, call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] }),
    ], { askUser: undefined });
    expect(names(events)).toEqual(['create_shape', 'validate']);
    expect(requests[0]!.tools.map(({ name }) => name)).not.toContain('ask_user');
    expect(requests[0]!.instructions).not.toContain('CONVERSATION');
    expect(JSON.stringify(requests[1]!.input)).toContain('toolDenied');
  });

  it('shows at most three questions in a run and never a malformed one', async () => {
    const { events, requests } = await deepseek([
      call('ask_user', { question: '' }, 'q0'),
      ...[1, 2, 3, 4].map((n) => call('ask_user', { question: `Question ${n}?` }, `q${n}`)),
      plan, call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] }),
    ]);
    expect(names(events)).toEqual(['ask_user', 'ask_user', 'ask_user', 'create_shape', 'validate']);
    expect(JSON.stringify(requests[1]!.input)).toContain('question must be');
    expect(JSON.stringify(requests[5]!.input)).toContain('already asked 3');
    expect(askRefusal({ question: 'Q?', options: ['a', 'b', 'c', 'd', 'e'] }, 0)).toContain('options');
    expect(askRefusal({ question: 'Q?', options: ['a', 2] }, 0)).toContain('options');
    expect(askRefusal({ question: 'x'.repeat(501) }, 0)).toContain('question');
  });

  it('drops the calls written before the answer', async () => {
    const early = { output: [...call('ask_user', { question: 'Which style?' }).output, ...plan.output, ...call('create_shape', {}, 'early').output] };
    const { events, requests } = await deepseek([
      early, plan, call('create_shape', {}, 'late'), call('validate', {}), call('review_draft', { results: ['met'] }),
    ]);
    expect(names(events)).toEqual(['ask_user', 'create_shape', 'validate']);
    expect(JSON.stringify(requests[1]!.input)).toContain('Written before the user answered');
  });

  it('stops a model that keeps sending refused questions', async () => {
    const { events, requests } = await deepseek(Array.from({ length: 20 }, (_, n) => call('ask_user', { question: '' }, `q${n}`)));
    expect(names(events)).toEqual([]);
    expect(requests).toHaveLength(4);
    expect(events.at(-1)).toMatchObject({ type: 'error', code: 'toolDenied' });
  });

  it('lets the model answer a question in words, after one chance to act instead', async () => {
    const chat = await deepseek([words('The loop lasts 2 s.'), words('ok')]);
    expect(chat.events.at(-1)).toMatchObject({ type: 'done', steps: 0, reply: 'The loop lasts 2 s.' });
    expect(chat.requests).toHaveLength(2);

    const announced = await deepseek([
      words('I will draw it now.'), plan, call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] }), words('Done.'),
    ]);
    expect(names(announced.events)).toEqual(['create_shape', 'validate']);
    expect(announced.events.at(-1)).not.toHaveProperty('reply');
  });

  it('reaches agent apps over MCP, and quality mode reviews only a run that edited', async () => {
    for (const [qualityMode, edits] of [[false, true], [true, true], [true, false]] as const) {
      const replies: unknown[] = [];
      let passes = 0;
      const agent: CliAgent = { label: 'Claude', run: async (launch) => {
        passes++;
        expect(launch.tools).toContain('ask_user');
        expect(launch.instructions).toContain('CONVERSATION');
        for (const [name, args] of [['ask_user', { question: 'Which style?' }], ...(edits ? [['create_shape', {}]] : [])]) {
          const response = await fetch(launch.mcpUrl, { method: 'POST', headers: { 'content-type': 'application/json' },
            body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }) });
          replies.push(((await response.json()) as { result: unknown }).result);
        }
      } };
      const events = await run({ cliAgent: () => agent, setup: new AgentSetup(async () => ({ code: 1, output: '' })) }, 'byok',
        { provider: 'claude', askUser: true, qualityMode, allowedTools: ['create_shape'] }, null);
      expect(passes).toBe(qualityMode && edits ? 2 : 1);
      expect(replies[0]).toEqual({ content: [{ type: 'text', text: '{"kind":"json","value":{"answer":null}}' }] });
      expect(events.at(-1)).toMatchObject({ type: 'done' });
    }
  });

  it('starts up to three named variants for an editor that can hold them', async () => {
    const start = (n: number, title: unknown = `Style ${n}`) => call('start_variant', { title }, `v${n}`);
    const { events, requests } = await deepseek([
      plan, start(0, ''), start(1), call('create_shape', {}, 's1'), start(2), call('create_shape', {}, 's2'), start(3), start(4),
      call('validate', {}), call('review_draft', { results: ['met'] }),
    ], { variants: true });
    expect(names(events)).toEqual(['start_variant', 'create_shape', 'start_variant', 'create_shape', 'start_variant', 'validate']);
    expect(requests[0]!.instructions).toContain('how many variants');
    expect(JSON.stringify(requests[2]!.input)).toContain('title must be');
    expect(JSON.stringify(requests[8]!.input)).toContain('already 3 variants');
    const old = await deepseek([plan, start(1), call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] })]);
    expect(names(old.events)).toEqual(['create_shape', 'validate']);
    expect(old.requests[0]!.instructions).not.toContain('VARIANTS');
  });

  it('skips the quality review pass when there are variants to pick from', async () => {
    let passes = 0;
    const agent: CliAgent = { label: 'Claude', run: async (launch) => {
      passes++;
      expect(launch.instructions).toContain('VARIANTS');
      for (const [name, args] of [['start_variant', { title: 'Ink' }], ['create_shape', {}]]) {
        await fetch(launch.mcpUrl, { method: 'POST', headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }) });
      }
    } };
    const events = await run({ cliAgent: () => agent, setup: new AgentSetup(async () => ({ code: 1, output: '' })) }, 'byok',
      { provider: 'claude', askUser: true, variants: true, qualityMode: true, allowedTools: ['create_shape'] });
    expect(passes).toBe(1);
    expect(events.at(-1)).toMatchObject({ type: 'done', steps: 2 });
  });
});

describe('apply_saved_motion', () => {
  const saved = [{ name: 'Jump', duration: 0.5, loops: false }, { name: 'Jump', duration: 9, loops: false }, { name: 'Float', duration: 2, loops: true }];
  const args = { name: 'Jump', ids: [2], animationId: 3 };

  it('offers the motions the user saved by name and leaves their arguments to the editor', async () => {
    const { events, requests } = await deepseek([
      plan, call('apply_saved_motion', args), call('validate', {}), call('review_draft', { results: ['met'] }), { output: [] },
    ], { savedMotions: saved });
    expect(names(events)).toEqual(['apply_saved_motion', 'validate']);
    expect(events.find(({ name }) => name === 'apply_saved_motion')).toMatchObject({ args });
    const tool = requests[0]!.tools.find(({ name }) => name === 'apply_saved_motion') as unknown as { description: string; parameters: { properties: { name: unknown } } };
    expect(tool.description).toContain('"Jump" (0.5 s), "Float" (2 s, loops)');
    expect(tool.parameters.properties.name).toEqual({ enum: ['Jump', 'Float'] });
  });

  it('is not there without saved motions, nor in a run that asked for none', async () => {
    const { events, requests } = await deepseek([call('apply_saved_motion', args), plan, call('create_shape', {}), call('validate', {}), call('review_draft', { results: ['met'] })]);
    expect(names(events)).toEqual(['create_shape', 'validate']);
    expect(requests[0]!.tools.map(({ name }) => name)).not.toContain('apply_saved_motion');
  });

  it('reaches an agent app too', async () => {
    const agent: CliAgent = { label: 'Claude', run: async (launch) => {
      await fetch(launch.mcpUrl, { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'apply_saved_motion', arguments: args } }) });
    } };
    const events = await run({ cliAgent: () => agent }, 'byok', { provider: 'claude', savedMotions: saved, allowedTools: ['create_shape'] });
    expect(names(events)).toEqual(['apply_saved_motion']);
  });

  it('refuses a list that is not one', () => {
    const one = saved[0]!;
    expect(savedMotions(undefined)).toEqual([]);
    for (const bad of ['x', [null], [{ ...one, name: ' ' }], [{ ...one, name: 'x'.repeat(41) }], [{ ...one, duration: 0 }], [{ ...one, loops: 1 }], Array(31).fill(one)]) {
      expect(savedMotions(bad)).toBeNull();
    }
  });
});

it('knows of every shared tool whether it changes the document', () => {
  for (const { name } of CORE_TOOL_DEFINITIONS) expect([name, EDIT_TOOL_NAMES.has(name)]).toEqual([name, !READ_TOOLS.has(name)]);
});
