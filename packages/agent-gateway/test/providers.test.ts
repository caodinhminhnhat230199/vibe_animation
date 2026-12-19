import { describe, expect, it, vi } from 'vitest';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { composeSideBySidePng, stripMotionDelta, validPng } from '../src/png.js';
import { ProviderPlanner, type ToolDefinition } from '../src/providers.js';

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
  it('normalizes OpenAI Responses calls and replays their exact call ID', async () => {
    const { fetcher, requests } = responder([
      { output: [{ type: 'function_call', call_id: 'call_1', name: 'create_shape', arguments: '{"kind":"rect"}' }] },
      { output: [{ type: 'message', content: [{ type: 'output_text', text: 'Done' }] }] },
    ]);
    const planner = new ProviderPlanner('openai', tools, { key: 'secret', model: 'test-model', fetcher });
    const signal = new AbortController().signal;
    const call = await planner.next('Draw a box', [], signal);
    expect(call).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
    expect(requests[0]?.url).toBe('https://api.openai.com/v1/responses');
    expect(requests[0]?.body).toMatchObject({ store: false, parallel_tool_calls: false,
      tools: [{ type: 'function', name: 'create_shape', parameters: tools[0]?.inputSchema }] });
    expect((requests[0]?.init.headers as Record<string, string>).Authorization).toBe('Bearer secret');
    expect(await planner.next('Draw a box', [{ ...call!, result }], signal)).toBeNull();
    expect(requests[1]?.body.input).toEqual([
      { role: 'user', content: 'Draw a box' },
      { type: 'function_call', call_id: 'call_1', name: 'create_shape', arguments: '{"kind":"rect"}' },
      { type: 'function_call_output', call_id: 'call_1', output: JSON.stringify(result) },
    ]);
  });

  it('uses Claude tool_use and tool_result blocks', async () => {
    const content = [{ type: 'tool_use', id: 'toolu_1', name: 'create_shape', input: { kind: 'rect' } }];
    const { fetcher, requests } = responder([{ content }, { content: [{ type: 'text', text: 'Done' }] }]);
    const planner = new ProviderPlanner('anthropic', tools, { key: 'secret', model: 'test-model', fetcher });
    const signal = new AbortController().signal;
    const call = await planner.next('Draw a box', [], signal);
    expect(call).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
    expect(requests[0]?.url).toBe('https://api.anthropic.com/v1/messages');
    expect(requests[0]?.body).toMatchObject({ tool_choice: { type: 'auto', disable_parallel_tool_use: true },
      tools: [{ name: 'create_shape', input_schema: tools[0]?.inputSchema }] });
    expect(await planner.next('Draw a box', [{ ...call!, result }], signal)).toBeNull();
    expect(requests[1]?.body.messages).toEqual([
      { role: 'user', content: 'Draw a box' },
      { role: 'assistant', content },
      { role: 'user', content: [{ type: 'tool_result', tool_use_id: 'toolu_1', content: JSON.stringify(result) }] },
    ]);
  });

  it('replays Gemini thought steps in stateless mode with a matched function_result', async () => {
    const steps = [{ type: 'thought', signature: 'opaque' },
      { type: 'function_call', id: 'call_1', name: 'create_shape', arguments: { kind: 'rect' } }];
    const { fetcher, requests } = responder([{ steps }, { steps: [{ type: 'model_output', content: [] }] }]);
    const planner = new ProviderPlanner('gemini', tools, { key: 'secret', model: 'test-model', fetcher });
    const signal = new AbortController().signal;
    const call = await planner.next('Draw a box', [], signal);
    expect(call).toEqual({ name: 'create_shape', args: { kind: 'rect' } });
    expect(requests[0]?.url).toBe('https://generativelanguage.googleapis.com/v1beta/interactions');
    expect(requests[0]?.body).toMatchObject({ store: false,
      tools: [{ type: 'function', name: 'create_shape', parameters: tools[0]?.inputSchema }] });
    expect(await planner.next('Draw a box', [{ ...call!, result }], signal)).toBeNull();
    expect(requests[1]?.body.input).toEqual([
      { type: 'user_input', content: [{ type: 'text', text: 'Draw a box' }] },
      ...steps,
      { type: 'function_result', name: 'create_shape', call_id: 'call_1',
        result: [{ type: 'text', text: JSON.stringify(result) }] },
    ]);
  });

  it('rejects malformed or parallel provider calls without executing any tool', async () => {
    const { fetcher } = responder([{ output: [
      { type: 'function_call', call_id: 'a', name: 'create_shape', arguments: '{}' },
      { type: 'function_call', call_id: 'b', name: 'create_shape', arguments: '{}' },
    ] }]);
    const planner = new ProviderPlanner('openai', tools, { key: 'secret', model: 'test-model', fetcher });
    await expect(planner.next('Draw', [], new AbortController().signal)).rejects.toThrow('providerParallelCalls');
  });

  it('rejects oversized provider responses before parsing them', async () => {
    const fetcher = vi.fn(async () => new Response(JSON.stringify({ output: 'x'.repeat(2_100_000) })));
    const planner = new ProviderPlanner('openai', tools, { key: 'secret', model: 'test-model', fetcher });
    await expect(planner.next('Draw', [], new AbortController().signal)).rejects.toThrow('providerResponseTooLarge');
  });

  it('sends only image metadata back to a provider', async () => {
    const { fetcher, requests } = responder([
      { output: [{ type: 'function_call', call_id: 'call_1', name: 'create_shape', arguments: '{}' }] },
      { output: [] },
    ]);
    const planner = new ProviderPlanner('openai', tools, { key: 'secret', model: 'test-model', fetcher });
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

it.each(['openai', 'anthropic', 'gemini'] as const)('sends reference frames to %s using its native image blocks', async (provider) => {
  const header = 'data:image/jpeg;base64,';
  const image = '/9j/2Q==';
  const { fetcher, requests } = responder([{ output: [], content: [], steps: [] }]);
  const planner = new ProviderPlanner(provider, tools, {
    key: 'test-key', model: 'vision-model', fetcher,
    references: [{ image: header + image, time: 1.5 }],
  });
  await planner.next('Draw a cat', [], new AbortController().signal);
  const contents = {
    openai: { role: 'user', content: [
      { type: 'input_text', text: 'Draw a cat' },
      { type: 'input_text', text: 'Video frame at 1.50 s' },
      { type: 'input_image', image_url: header + image },
    ] },
    anthropic: { role: 'user', content: [
      { type: 'text', text: 'Draw a cat' },
      { type: 'text', text: 'Video frame at 1.50 s' },
      { type: 'image', source: { type: 'base64', media_type: 'image/jpeg', data: image } },
    ] },
    gemini: { type: 'user_input', content: [
      { type: 'text', text: 'Draw a cat' },
      { type: 'text', text: 'Video frame at 1.50 s' },
      { type: 'image', mime_type: 'image/jpeg', data: image },
    ] },
  };
  expect(requests[0]?.body[provider === 'anthropic' ? 'messages' : 'input']).toEqual([contents[provider]]);
});

it.each(['openai', 'anthropic', 'gemini'] as const)('returns a native image result to an opt-in %s model', async (provider) => {
  const name = 'render_frame';
  const responses = {
    openai: [{ output: [{ type: 'function_call', call_id: 'frame', name, arguments: '{}' }] }, { output: [] }],
    anthropic: [{ content: [{ type: 'tool_use', id: 'frame', name, input: {} }] }, { content: [] }],
    gemini: [{ steps: [{ type: 'function_call', id: 'frame', name, arguments: {} }] }, { steps: [] }],
  };
  const { fetcher, requests } = responder(responses[provider]);
  const planner = new ProviderPlanner(provider, renderTools, { key: 'test-key', model: 'vision-model', renderReview: true, fetcher });
  const signal = new AbortController().signal;
  const call = await planner.next('Draw a cat', [], signal);
  await planner.next('Draw a cat', [{ ...call!, result: { kind: 'png', base64: png } }], signal);
  const text = 'Current draft preview from render_frame';
  const expected = {
    openai: { type: 'function_call_output', call_id: 'frame', output: [
      { type: 'input_text', text }, { type: 'input_image', image_url: `data:image/png;base64,${png}` },
    ] },
    anthropic: { role: 'user', content: [{ type: 'tool_result', tool_use_id: 'frame', content: [
      { type: 'text', text }, { type: 'image', source: { type: 'base64', media_type: 'image/png', data: png } },
    ] }] },
    gemini: { type: 'function_result', name, call_id: 'frame', result: [
      { type: 'text', text }, { type: 'image', mime_type: 'image/png', data: png },
    ] },
  };
  const transcript = requests[1]?.body[provider === 'anthropic' ? 'messages' : 'input'] as unknown[];
  expect(transcript.at(-1)).toEqual(expected[provider]);
});

it('omits render instructions when the provided tools exclude rendering', async () => {
  const { fetcher, requests } = responder([{ output: [] }]);
  const planner = new ProviderPlanner('openai', tools, { key: 'test-key', model: 'vision-model', renderReview: true, fetcher });
  await planner.next('Draw a cat', [], new AbortController().signal);
  expect(requests[0]?.body.instructions).not.toContain('render_frame');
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

  const { fetcher: openaiFetch, requests: openaiReqs } = responder([{ output: [] }]);
  const openaiPlanner = new ProviderPlanner('openai', [...CORE_TOOL_DEFINITIONS], {
    key: 'test-key', model: 'test-model', fetcher: openaiFetch,
  });
  await openaiPlanner.next('Draw a box', [], signal);
  const sentOpenAi = (openaiReqs[0]?.body.tools as Array<{ name: string; parameters: Record<string, unknown> }>)
    .find((tool) => tool.name === 'apply_commands');
  expect(sentOpenAi).toBeDefined();
  expect(readOps(sentOpenAi!.parameters)).toContain('duplicate');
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
