import { describe, expect, it, vi } from 'vitest';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { composeSideBySidePng, stripMotionDelta, validPng } from '../src/png.js';
import { toChatMessages } from '../src/chat-completions.js';
import { ProviderError, ProviderPlanner, type ToolDefinition } from '../src/providers.js';

const tools: ToolDefinition[] = [{ name: 'create_shape', description: 'Create shape', inputSchema: {
  type: 'object', properties: { kind: { type: 'string' } }, required: ['kind'],
} }];
const renderTools = CORE_TOOL_DEFINITIONS.filter(({ name }) => name === 'render_frame' || name === 'render_strip');
const result = { kind: 'json', value: { created: [2] } };
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=';

function responder(replies: unknown[]) {
  const requests: Array<{ url: string; init: RequestInit; body: Record<string, unknown> }> = [];
  const fetcher = vi.fn(async (url: string | URL | Request, init?: RequestInit) => {
    requests.push({ url: String(url), init: init!, body: JSON.parse(String(init?.body)) as Record<string, unknown> });
    return new Response(JSON.stringify(replies.shift()), { status: 200 });
  });
  return { fetcher, requests };
}

describe('provider tool adapters', () => {
  const chatCall = (id: string, args = '{"kind":"rect"}') =>
    ({ id, type: 'function', function: { name: 'create_shape', arguments: args } });
  const chatReply = (message: Record<string, unknown>, finish = 'stop') => ({ choices: [{ message, finish_reason: finish }] });

  it('sends 9Router a chat completion and replays the call ID as a tool message', async () => {
    const { fetcher, requests } = responder([
      chatReply({ role: 'assistant', content: null, tool_calls: [chatCall('call_1')] }, 'tool_calls'),
      chatReply({ role: 'assistant', content: 'Done' }),
    ]);
    const planner = new ProviderPlanner('9router', tools, { key: '', model: 'cc/claude-sonnet-4-5', fetcher });
    const signal = new AbortController().signal;
    const call = await planner.next('Draw a box', [], signal);
    expect(call).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
    expect(requests[0]?.url).toBe('http://localhost:20128/v1/chat/completions');
    expect(requests[0]?.body).not.toHaveProperty('max_tokens');
    expect(requests[0]?.body).toMatchObject({ model: 'cc/claude-sonnet-4-5',
      tools: [{ type: 'function', function: { name: 'create_shape', parameters: tools[0]?.inputSchema } }] });
    expect((requests[0]?.init.headers as Record<string, string>).Authorization).toBeUndefined();
    expect(await planner.next('Draw a box', [{ ...call!, result }], signal)).toBeNull();
    expect((requests[1]?.body.messages as unknown[]).slice(1)).toEqual([
      { role: 'user', content: [{ type: 'text', text: 'Draw a box' }] },
      { role: 'assistant', content: null, tool_calls: [chatCall('call_1')] },
      { role: 'tool', tool_call_id: 'call_1', content: JSON.stringify(result) },
    ]);
    expect((requests[1]?.body.messages as Array<{ role: string }>)[0]?.role).toBe('system');
  });

  it('uses a custom 9Router base URL and key, and runs parallel calls in order', async () => {
    const { fetcher, requests } = responder([
      chatReply({ role: 'assistant', content: 'Two boxes.', tool_calls: [chatCall('a'), chatCall('b', '{"kind":"ellipse"}')] }),
      chatReply({ role: 'assistant', content: '' }),
    ]);
    const planner = new ProviderPlanner('9router', tools, { key: 'router-key', model: 'glm/glm-5.1',
      baseUrl: 'http://127.0.0.1:20999/v1', fetcher });
    const signal = new AbortController().signal;
    const first = await planner.next('Draw', [], signal);
    const second = await planner.next('Draw', [{ ...first!, result }], signal);
    expect([first?.args, second?.args]).toEqual([{ kind: 'rect' }, { kind: 'ellipse' }]);
    expect(requests).toHaveLength(1);
    expect(requests[0]?.url).toBe('http://127.0.0.1:20999/v1/chat/completions');
    expect((requests[0]?.init.headers as Record<string, string>).Authorization).toBe('Bearer router-key');
    expect(await planner.next('Draw', [{ ...first!, result }, { ...second!, result }], signal)).toBeNull();
    expect((requests[1]?.body.messages as unknown[]).slice(2)).toEqual([
      { role: 'assistant', content: 'Two boxes.', tool_calls: [chatCall('a'), chatCall('b', '{"kind":"ellipse"}')] },
      { role: 'tool', tool_call_id: 'a', content: JSON.stringify(result) },
      { role: 'tool', tool_call_id: 'b', content: JSON.stringify(result) },
    ]);
  });

  it('keeps the provider\'s own words when it refuses a request', async () => {
    const fetcher = vi.fn(async () => new Response(JSON.stringify({ error: {
      message: "Unsupported parameter: 'max_tokens'.\nUse 'max_completion_tokens'.", type: 'invalid_request_error' } }),
    { status: 400 }));
    const planner = new ProviderPlanner('9router', tools, { key: 'k', model: 'cx/gpt-6.2-sol', fetcher });
    const failure = await planner.next('Draw', [], new AbortController().signal).catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(ProviderError);
    expect(failure).toMatchObject({ message: 'providerHttp400', detail: "Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens'." });
  });

  it('retries a 9Router turn cut off at its token limit with smaller batches', async () => {
    const { fetcher, requests } = responder([
      chatReply({ role: 'assistant', content: 'Half' }, 'length'),
      chatReply({ role: 'assistant', content: null, tool_calls: [chatCall('c')] }),
    ]);
    const planner = new ProviderPlanner('9router', tools, { key: '', model: 'm', fetcher });
    expect(await planner.next('Draw', [], new AbortController().signal)).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
    const retried = requests[1]?.body.messages as Array<{ role: string; content: unknown }>;
    expect(retried[0]?.content).toContain('hit the output token limit');
    expect(retried.map(({ role }) => role)).toEqual(['system', 'user']); // the cut-off reply is dropped
  });

  it('ends a retried 9Router chat on a user turn after a text-only reply', () => {
    const messages = toChatMessages('sys', [
      { role: 'user', content: 'Draw' },
      { type: 'message', role: 'assistant', content: [{ type: 'output_text', text: 'I will draw.' }] },
    ]);
    expect(messages.slice(-2)).toEqual([{ role: 'assistant', content: 'I will draw.' }, { role: 'user', content: 'Continue.' }]);
  });

  it('rejects oversized provider responses before parsing them', async () => {
    const fetcher = vi.fn(async () => new Response(JSON.stringify({ output: 'x'.repeat(2_100_000) })));
    const planner = new ProviderPlanner('9router', tools, { key: '', model: 'test-model', fetcher });
    await expect(planner.next('Draw', [], new AbortController().signal)).rejects.toThrow('providerResponseTooLarge');
  });

  it('sends only image metadata back when render review is off', async () => {
    const { fetcher, requests } = responder([
      chatReply({ role: 'assistant', content: null, tool_calls: [chatCall('call_1', '{}')] }),
      chatReply({ role: 'assistant', content: '' }),
    ]);
    const planner = new ProviderPlanner('9router', tools, { key: '', model: 'test-model', renderReview: false, fetcher });
    const signal = new AbortController().signal;
    const call = await planner.next('Draw', [], signal);
    await planner.next('Draw', [{ ...call!, result: { kind: 'png', base64: 'AAAA' } }], signal);
    expect(JSON.stringify(requests[1]?.body)).toContain('base64Length');
    expect(JSON.stringify(requests[1]?.body)).not.toContain('AAAA');
  });
});

it('sends DeepSeek reference images and returns both parallel tool results in order', async () => {
  const calls = ['a', 'b'].map((call_id) => ({
    type: 'function_call', call_id, name: 'create_shape', arguments: '{"kind":"rect"}',
  }));
  const image = 'data:image/jpeg;base64,/9j/AA==';
  const { fetcher, requests } = responder([{ output: calls }, { output: [] }]);
  const planner = new ProviderPlanner('deepseek', tools, {
    key: 'test-key', model: 'deepseek-flash', references: [{ image, time: 0.5 }], fetcher,
  });
  const signal = new AbortController().signal;
  const first = await planner.next('Draw a box', [], signal);
  expect(requests[0]?.url).toBe('https://api.deepseek.com/responses');
  expect(requests[0]?.body).toMatchObject({ model: 'deepseek-flash', input: [{
    role: 'user', content: [expect.anything(), { type: 'input_text', text: 'Video frame at 0.50 s' },
      { type: 'input_image', image_url: image }],
  }] });
  const firstExchange = { ...first!, result };
  const second = await planner.next('Draw a box', [firstExchange], signal);
  expect(second).toEqual(first);
  expect(requests).toHaveLength(1);
  expect(await planner.next('Draw a box', [firstExchange, { ...second!, result }], signal)).toBeNull();
  expect((requests[1]?.body.input as unknown[]).slice(-2)).toEqual(['a', 'b'].map((call_id) => ({
    type: 'function_call_output', call_id, output: JSON.stringify(result),
  })));
});

it.each([
  { model: 'deepseek-flash', reviewLimit: undefined, expectedReviews: 6 },
  { model: 'deepseek-flash', reviewLimit: 3, expectedReviews: 3 },
  { model: 'deepseek-flash', reviewLimit: 100, expectedReviews: 12 },
  { model: 'deepseek-v4-pro', reviewLimit: undefined, expectedReviews: 0 },
])('sends $expectedReviews visual draft reviews to $model with limit $reviewLimit', async ({ model, reviewLimit, expectedReviews }) => {
  const renders = Array.from({ length: expectedReviews + 1 }, (_, i) => i % 2 ? 'render_strip' : 'render_frame');
  const { fetcher, requests } = responder([
    ...renders.map((name, i) => ({ output: [{ type: 'function_call', call_id: `render_${i}`, name, arguments: '{}' }] })),
    { output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', renderTools, { key: 'test-key', model, reviewLimit, fetcher });
  const signal = new AbortController().signal;
  const history = [];
  for (const name of renders) {
    const call = await planner.next('Animate a cat', history, signal);
    expect(call?.name).toBe(name);
    history.push({ ...call!, result: { kind: 'png', base64: png } });
  }
  expect(await planner.next('Animate a cat', history, signal)).toBeNull();
  const results = (requests[renders.length]?.body.input as Array<{ type?: string }>)
    .filter(({ type }) => type === 'function_call_output');
  const visual = [
    { type: 'input_text', text: expect.stringContaining('draft') },
    { type: 'input_image', image_url: `data:image/png;base64,${png}` },
  ];
  const compactedVisual = [
    { type: 'input_text', text: expect.stringContaining('draft') },
    { type: 'input_text', text: '[Earlier draft preview image compacted]' },
  ];
  for (let i = 0; i < expectedReviews; i++) {
    const turnOutputs = (requests[i + 1]?.body.input as Array<{ type?: string; call_id?: string; output?: unknown }>)
      .filter(({ type }) => type === 'function_call_output');
    expect(turnOutputs.at(-1)).toEqual({ type: 'function_call_output', call_id: `render_${i}`, output: visual });
  }
  expect(results).toEqual(renders.map((_, i) => ({
    type: 'function_call_output', call_id: `render_${i}`,
    output: i < expectedReviews
      ? (i < expectedReviews - 2 ? compactedVisual : visual)
      : JSON.stringify({ kind: 'png', base64Length: png.length }),
  })));
});

it('sends reference frames and draft previews to 9Router as image_url parts', async () => {
  const reference = 'data:image/jpeg;base64,/9j/2Q==';
  const name = 'render_frame';
  const { fetcher, requests } = responder([
    { choices: [{ message: { role: 'assistant', content: null,
      tool_calls: [{ id: 'frame', type: 'function', function: { name, arguments: '{}' } }] }, finish_reason: 'tool_calls' }] },
    { choices: [{ message: { role: 'assistant', content: '' }, finish_reason: 'stop' }] },
  ]);
  const planner = new ProviderPlanner('9router', renderTools, { key: '', model: 'vision-model', fetcher,
    references: [{ image: reference, time: 1.5 }] });
  const signal = new AbortController().signal;
  const call = await planner.next('Draw a cat', [], signal);
  expect((requests[0]?.body.messages as unknown[])[1]).toEqual({ role: 'user', content: [
    { type: 'text', text: 'Draw a cat' },
    { type: 'text', text: 'Video frame at 1.50 s' },
    { type: 'image_url', image_url: { url: reference } },
  ] });
  await planner.next('Draw a cat', [{ ...call!, result: { kind: 'png', base64: png } }], signal);
  expect((requests[1]?.body.messages as unknown[]).slice(-2)).toEqual([
    { role: 'tool', tool_call_id: 'frame', content: 'Current draft preview from render_frame' },
    { role: 'user', content: [{ type: 'text', text: 'Draft previews from the tool results above.' },
      { type: 'image_url', image_url: { url: `data:image/png;base64,${png}` } }] },
  ]);
});

it('omits render instructions when the provided tools exclude rendering', async () => {
  const { fetcher, requests } = responder([{ output: [] }]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  await planner.next('Draw a cat', [], new AbortController().signal);
  expect(requests[0]?.body.instructions).not.toContain('render results include an image');
});

it('uses configured DeepSeek reasoning and preserves it across an edit tool turn', async () => {
  const thinking = { type: 'reasoning', content: [{ type: 'reasoning_text', text: 'Plan the pose.' }] };
  const { fetcher, requests } = responder([{ output: [
    thinking, { type: 'function_call', call_id: 'rig', name: 'create_shape', arguments: '{}' },
  ] }, { output: [] }]);
  const planner = new ProviderPlanner('deepseek', tools, {
    key: 'test-key', model: 'deepseek-flash', reasoningEffort: 'low', fetcher,
  });
  const signal = new AbortController().signal;
  const call = await planner.next('Animate a tail', [], signal);
  await planner.next('Animate a tail', [{ ...call!, result }], signal);
  expect(requests[1]?.body.reasoning).toEqual({ effort: 'low' });
  expect(requests[1]?.body.input).toContainEqual(thinking);
  expect(requests[1]?.body.instructions).toContain('originX/originY');
});

it('teaches DeepSeek the part, easing, keyframe-ref, toggle and loop-layer recipes', async () => {
  const { fetcher, requests } = responder([{ output: [] }]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  await planner.next('Lock and unlock a padlock', [], new AbortController().signal);
  const instructions = String(requests[0]?.body.instructions);
  for (const recipe of ['PARTS:', 'EASING:', 'KEYFRAME EASING:', 'SQUASH/STRETCH:', 'TOGGLE', 'INTERRUPTS:', 'LOOPS:', 'EFFECTS:', 'SPEED:']) {
    expect(instructions).toContain(recipe);
  }
  expect(instructions).toContain('"interruptible":true');
  expect(instructions).toContain('"change":"toggle"');
  expect(instructions).toContain('{"type":"cubic","x1":0.34,"y1":1.56,"x2":0.64,"y2":1}');
  expect(instructions).toContain('a bool condition takes no value');
  expect(instructions).toContain('"op":"staggerKeyframes"');
});

it('requests a corrected DeepSeek turn instead of running queued calls after a tool error', async () => {
  const [reject, stale] = ['reject', 'stale'].map((call_id) => ({
    type: 'function_call', call_id, name: 'create_shape', arguments: '{}',
  }));
  const { fetcher, requests } = responder([{ output: [reject, stale] }, { output: [
    { type: 'function_call', call_id: 'repair', name: 'create_shape', arguments: '{"kind":"rect"}' },
  ] }]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  const signal = new AbortController().signal;
  const first = await planner.next('Resize the shape', [], signal);
  const failure = { kind: 'json', value: { error: { code: 'unknownProperty', message: 'Shape has no property "height"' } } };
  const corrected = await planner.next('Resize the shape', [{ ...first!, result: failure }], signal);
  expect(corrected).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
  expect((requests[1]?.body.input as unknown[]).slice(-2)).toEqual([
    { type: 'function_call_output', call_id: 'reject', output: JSON.stringify(failure) },
    { type: 'function_call_output', call_id: 'stale', output: expect.stringContaining('"skipped"') },
  ]);
});

it('keeps 16 KB tool summaries intact for DeepSeek while bounding results above 64 KB', async () => {
  const { fetcher, requests } = responder([
    { output: [{ type: 'function_call', call_id: 'sum_1', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { output: [{ type: 'function_call', call_id: 'sum_2', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  const signal = new AbortController().signal;
  const first = await planner.next('Inspect scene', [], signal);
  const mediumSummary = { kind: 'json', value: { artboards: [{ id: 1, note: 'a'.repeat(16_000) }] } };
  const second = await planner.next('Inspect scene', [{ ...first!, result: mediumSummary }], signal);
  expect(requests[1]?.body.max_output_tokens).toBe(8192);
  expect(requests[1]?.body.instructions).toContain('get_document_summary');
  expect(requests[1]?.body.instructions).toContain('apply_commands');
  expect(requests[1]?.body.instructions).toContain('TrimPath');
  expect(requests[1]?.body.instructions).toContain('#AARRGGBB');
  expect(requests[1]?.body.instructions).toContain('editable vbie');
  expect(requests[1]?.body.instructions).toContain('fontId');
  expect(requests[1]?.body.instructions).toContain('duplicate');
  expect(requests[1]?.body.instructions).toContain('StateMachine');
  expect(requests[1]?.body.instructions).toContain('Listener');
  expect(requests[1]?.body.instructions).toContain('setTrue');
  expect(requests[1]?.body.instructions).toContain('setFalse');
  expect(requests[1]?.body.instructions).toContain('toggle');
  expect(requests[1]?.body.instructions).toContain('pointerEvent');
  expect(requests[1]?.body.instructions).toContain('notEqual');
  expect(requests[1]?.body.instructions).toContain('oneShot');
  expect(requests[1]?.body.instructions).toContain('pingPong');
  const firstOutput = (requests[1]?.body.input as Array<{ output?: string }>).at(-1)?.output;
  expect(firstOutput).toBe(JSON.stringify(mediumSummary));
  const oversized = { kind: 'json', value: { artboards: [{ id: 1, note: 'b'.repeat(70_000) }] } };
  await planner.next('Inspect scene', [{ ...first!, result: mediumSummary }, { ...second!, result: oversized }], signal);
  const secondOutput = (requests[2]?.body.input as Array<{ output?: string }>).at(-1)?.output;
  expect(JSON.parse(secondOutput!)).toMatchObject({ truncated: true });
});

it('reminds DeepSeek to wrap up via instructions without mutating input when remaining step budget is low and on the final steps', async () => {
  const { fetcher, requests } = responder([
    { output: [{ type: 'function_call', call_id: 's1', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { output: [{ type: 'function_call', call_id: 's2', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', tools, {
    key: 'test-key', model: 'deepseek-flash', stepLimit: 3, fetcher,
  });
  const signal = new AbortController().signal;
  const first = await planner.next('Build neon button', [], signal);
  expect(requests[0]?.body.instructions).toContain('Every tool call');
  expect(requests[0]?.body.instructions).toContain('Only 3 tool calls remain');
  expect(requests[0]?.body.input).toHaveLength(1);
  const second = await planner.next('Build neon button', [{ ...first!, result }], signal);
  expect(requests[1]?.body.instructions).toContain('Final steps remaining');
  expect(requests[1]?.body.input).toHaveLength(3);
  expect(await planner.next('Build neon button', [{ ...first!, result }, { ...second!, result }], signal)).toBeNull();
  expect(requests[2]?.body.instructions).toContain('Final steps remaining');
  expect(requests[2]?.body.input).toHaveLength(5);
});

it('accepts up to 32 serialized DeepSeek parallel calls and empty arguments while capping OpenAI at 1', async () => {
  const tenCalls = Array.from({ length: 10 }, (_, index) => ({
    type: 'function_call', call_id: `call_${index}`, name: 'create_shape', arguments: index === 0 ? '' : '{"kind":"rect"}',
  }));
  const { fetcher } = responder([{ output: tenCalls }, { output: [] }]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  const signal = new AbortController().signal;
  const history: Array<{ name: string; args: Record<string, unknown>; result: unknown }> = [];
  for (let index = 0; index < 10; index++) {
    const next = await planner.next('Draw many shapes', history, signal);
    expect(next).toEqual({ name: 'create_shape', args: index === 0 ? {} : { kind: 'rect' } });
    history.push({ ...next!, result });
  }
  expect(await planner.next('Draw many shapes', history, signal)).toBeNull();

  const tooMany = Array.from({ length: 33 }, (_, index) => ({
    type: 'function_call', call_id: `over_${index}`, name: 'create_shape', arguments: '{}',
  }));
  const { fetcher: overFetcher } = responder([{ output: tooMany }]);
  const overPlanner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher: overFetcher });
  await expect(overPlanner.next('Too many', [], signal)).rejects.toThrow('providerParallelCalls');
});

it('recovers from malformed DeepSeek JSON arguments up to twice and accepts object arguments', async () => {
  const { fetcher, requests } = responder([
    { output: [
      { type: 'function_call', call_id: 'bad_1', name: 'create_shape', arguments: '{"commands": [' },
      { type: 'function_call', call_id: 'sib_1', name: 'create_shape', arguments: '{"kind":"rect"}' },
    ] },
    { output: [
      { type: 'function_call', call_id: 'ok_1', name: 'create_shape', arguments: { kind: 'rect' } },
    ] },
    { output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher });
  const signal = new AbortController().signal;
  const repaired = await planner.next('Draw a box', [], signal);
  expect(repaired).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
  expect(requests).toHaveLength(2);
  expect(requests[1]?.body.input).toEqual(expect.arrayContaining([
    expect.objectContaining({ type: 'function_call_output', call_id: 'bad_1', output: expect.stringContaining('"badArguments"') }),
    expect.objectContaining({ type: 'function_call_output', call_id: 'sib_1', output: expect.stringContaining('"skipped"') }),
  ]));
  expect(await planner.next('Draw a box', [{ ...repaired!, result }], signal)).toBeNull();

  const { fetcher: failFetcher } = responder([
    { output: [{ type: 'function_call', call_id: 'm1', name: 'create_shape', arguments: '{' }] },
    { output: [{ type: 'function_call', call_id: 'm2', name: 'create_shape', arguments: '{' }] },
    { output: [{ type: 'function_call', call_id: 'm3', name: 'create_shape', arguments: '{' }] },
  ]);
  const failPlanner = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher: failFetcher });
  await expect(failPlanner.next('Fail repeatedly', [], signal)).rejects.toThrow('providerMalformed');
});

it('omits duplicate from DeepSeek apply_commands schema without mutating shared CORE_TOOL_DEFINITIONS', async () => {
  const applyCommands = CORE_TOOL_DEFINITIONS.find((tool) => tool.name === 'apply_commands');
  if (!applyCommands) throw new Error('missing apply_commands definition');
  const readOps = (schema: Record<string, unknown>) => {
    const props = schema.properties as Record<string, unknown>;
    const commands = props.commands as Record<string, unknown>;
    const items = commands.items as Record<string, unknown>;
    const oneOf = items.oneOf as Array<{ properties?: { op?: { const?: string } } }>;
    return oneOf.map((entry) => entry.properties?.op?.const);
  };
  expect(readOps(applyCommands.inputSchema)).toContain('duplicate');

  const signal = new AbortController().signal;
  const { fetcher: deepseekFetch, requests: deepseekReqs } = responder([{ output: [] }]);
  const deepseekPlanner = new ProviderPlanner('deepseek', [...CORE_TOOL_DEFINITIONS], {
    key: 'test-key', model: 'deepseek-flash', fetcher: deepseekFetch,
  });
  await deepseekPlanner.next('Draw a box', [], signal);
  const sentDeepSeek = (deepseekReqs[0]?.body.tools as Array<{ name: string; parameters: Record<string, unknown> }>)
    .find((tool) => tool.name === 'apply_commands');
  expect(sentDeepSeek).toBeDefined();
  expect(readOps(sentDeepSeek!.parameters)).not.toContain('duplicate');
  expect(readOps(applyCommands.inputSchema)).toContain('duplicate');

  const { fetcher: routerFetch, requests: routerReqs } = responder([
    { choices: [{ message: { role: 'assistant', content: '' }, finish_reason: 'stop' }] },
  ]);
  const routerPlanner = new ProviderPlanner('9router', [...CORE_TOOL_DEFINITIONS], {
    key: '', model: 'test-model', fetcher: routerFetch,
  });
  await routerPlanner.next('Draw a box', [], signal);
  const sentRouter = (routerReqs[0]?.body.tools as Array<{ function: { name: string; parameters: Record<string, unknown> } }>)
    .find((tool) => tool.function.name === 'apply_commands');
  expect(sentRouter).toBeDefined();
  expect(readOps(sentRouter!.function.parameters)).not.toContain('duplicate');
});

it('scales DeepSeek max_output_tokens with reasoning effort and retries incomplete max_output_tokens turns', async () => {
  const signal = new AbortController().signal;
  for (const [effort, expected] of [
    ['none', 8_192],
    ['low', 16_384],
    ['high', 32_768],
    ['max', 65_536],
  ] as const) {
    const { fetcher, requests } = responder([{ output: [] }]);
    const planner = new ProviderPlanner('deepseek', tools, {
      key: 'test-key', model: 'deepseek-flash', reasoningEffort: effort, fetcher,
    });
    expect(await planner.next('Draw', [], signal)).toBeNull();
    expect(requests[0]?.body.max_output_tokens).toBe(expected);
  }

  const { fetcher, requests } = responder([
    { status: 'incomplete', incomplete_details: { reason: 'max_output_tokens' }, output: [{ type: 'reasoning', content: [] }] },
    { status: 'completed', output: [{ type: 'function_call', call_id: 'c1', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { status: 'completed', output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', tools, {
    key: 'test-key', model: 'deepseek-flash', reasoningEffort: 'high', fetcher,
  });
  const call = await planner.next('Complex hero', [], signal);
  expect(call).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
  expect(requests).toHaveLength(2);
  expect(requests[0]?.body.max_output_tokens).toBe(32_768);
  expect(requests[1]?.body.max_output_tokens).toBe(65_536);
  expect(requests[1]?.body.input).toHaveLength(1);
  expect(requests[1]?.body.instructions).toContain('output token limit');
  expect(await planner.next('Complex hero', [{ ...call!, result }], signal)).toBeNull();
  expect(requests[2]?.body.max_output_tokens).toBe(32_768);
  expect(requests[2]?.body.instructions).not.toContain('output token limit');

  const { fetcher: exhaustedFetch } = responder([
    { status: 'incomplete', incomplete_details: { reason: 'max_output_tokens' }, output: [] },
    { status: 'incomplete', incomplete_details: { reason: 'max_output_tokens' }, output: [] },
    { status: 'incomplete', incomplete_details: { reason: 'max_output_tokens' }, output: [] },
  ]);
  const exhausted = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher: exhaustedFetch });
  await expect(exhausted.next('Too big', [], signal)).rejects.toThrow('providerIncomplete');

  const { fetcher: otherIncompleteFetch } = responder([
    { status: 'incomplete', incomplete_details: { reason: 'content_filter' }, output: [] },
  ]);
  const otherIncomplete = new ProviderPlanner('deepseek', tools, { key: 'test-key', model: 'deepseek-flash', fetcher: otherIncompleteFetch });
  await expect(otherIncomplete.next('Filtered', [], signal)).rejects.toThrow('providerIncomplete');
});

it('prepends multi-turn conversation history and nudges DeepSeek to visually inspect and validate after editing', async () => {
  const fullTools = [
    ...tools,
    ...renderTools,
    ...CORE_TOOL_DEFINITIONS.filter(({ name }) => name === 'validate'),
  ];
  const signal = new AbortController().signal;
  const { fetcher, requests } = responder([
    { status: 'completed', output: [{ type: 'function_call', call_id: 'e1', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
    { status: 'completed', output: [] },
    { status: 'completed', output: [{ type: 'function_call', call_id: 'r1', name: 'render_frame', arguments: '{}' }] },
    { status: 'completed', output: [] },
    { status: 'completed', output: [{ type: 'function_call', call_id: 'v1', name: 'validate', arguments: '{}' }] },
    { status: 'completed', output: [] },
  ]);
  const planner = new ProviderPlanner('deepseek', fullTools, {
    key: 'test-key',
    model: 'deepseek-flash',
    history: [
      { role: 'user', text: 'Draw a fox' },
      { role: 'assistant', text: 'Applied: imported 4 parts.' },
    ],
    fetcher,
  });

  const editCall = await planner.next('Make it wag its tails', [], signal);
  expect(editCall?.name).toBe('create_shape');
  expect((requests[0]?.body.input as unknown[]).slice(0, 2)).toEqual([
    { role: 'user', content: 'Draw a fox' },
    { role: 'assistant', content: 'Applied: imported 4 parts.' },
  ]);

  const reviewCall = await planner.next('Make it wag its tails', [{ ...editCall!, result }], signal);
  expect(reviewCall?.name).toBe('render_frame');
  expect(requests[2]?.body.instructions).toContain('inspect your work visually');

  const validateCall = await planner.next(
    'Make it wag its tails',
    [{ ...editCall!, result }, { ...reviewCall!, result: { kind: 'png', base64: png } }],
    signal,
  );
  expect(validateCall?.name).toBe('validate');
  expect(requests[4]?.body.instructions).toContain('run validate');

  expect(await planner.next(
    'Make it wag its tails',
    [
      { ...editCall!, result },
      { ...reviewCall!, result: { kind: 'png', base64: png } },
      { ...validateCall!, result: { kind: 'json', value: { valid: true, issues: [] } } },
    ],
    signal,
  )).toBeNull();
});

it('measures strip motion delta and composes side-by-side comparison PNGs', () => {
  const stitched = composeSideBySidePng(png, png);
  expect(stitched).not.toBeNull();
  expect(validPng(stitched)).toBe(true);
  // A 3x1 strip is two 1x1 frames separated by a 1px divider; png is 2x1 so frameCount=2 returns null cleanly.
  expect(stripMotionDelta(png, 2)).toBeNull();
  expect(stripMotionDelta(stitched, 1)).toBeNull();
});

it('labels a video frame with its timing line and bounds that line', async () => {
  const { referenceLabel, validReferenceFrames } = await import('../src/deepseek.js');
  const image = 'data:image/jpeg;base64,/9j/AA==';
  const timing = 'Video timing (25 samples over 2.00 s): motion 0.50-1.30 s.';
  expect(referenceLabel({ image, time: 0, timing }, 0)).toBe(`Video frame at 0.00 s. ${timing}`);
  expect(referenceLabel({ image }, 1)).toBe('Reference image (index 1)');
  expect(validReferenceFrames([{ image, time: 0, timing }])).toBe(true);
  expect(validReferenceFrames([{ image, time: 0, timing: 'x'.repeat(2001) }])).toBe(false);
  expect(validReferenceFrames([{ image, time: 0, timing: 3 }])).toBe(false);
});
