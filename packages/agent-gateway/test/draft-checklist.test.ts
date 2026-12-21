import { expect, it } from 'vitest';
import { ProviderPlanner } from '../src/providers.js';

it('records a plan before editing and reports prompt checks after validation', async () => {
  const plan = { parts: 'Body and shackle', timeline: 'Open in 200 ms', states: 'Closed and open', checks: ['Click toggles'] };
  const proposed = (call_id: string, name: string, args: unknown) => ({
    output: [{ type: 'function_call', call_id, name, arguments: JSON.stringify(args) }],
  });
  const replies = [
    proposed('early-edit', 'create_shape', {}),
    proposed('plan', 'plan_draft', plan),
    proposed('edit', 'create_shape', {}),
    proposed('validate', 'validate', {}),
    { output: [] },
    proposed('bad-review', 'review_draft', { results: [] }),
    proposed('review', 'review_draft', { results: ['met'] }),
    { output: [] },
  ];
  const requests: Array<Record<string, unknown>> = [];
  const checklists: unknown[] = [];
  const planner = new ProviderPlanner('deepseek', ['create_shape', 'validate'].map((name) => ({
    name, description: name, inputSchema: {},
  })), {
    key: 'fake-key', model: 'fake-model',
    fetcher: async (_url, request) => {
      requests.push(JSON.parse(String(request?.body)) as Record<string, unknown>);
      return Response.json(replies.shift());
    },
    onChecklist: (checklist: unknown) => checklists.push(checklist),
  });
  const signal = new AbortController().signal;
  const edit = await planner.next('Make a lock that opens on click', [], signal);
  expect(edit?.name).toBe('create_shape');
  expect(checklists).toEqual([{ ...plan, checks: [{ label: 'Click toggles', status: 'pending' }] }]);
  expect(requests[1]?.input).toContainEqual(expect.objectContaining({
    type: 'function_call_output', call_id: 'early-edit',
  }));
  const editResult = { ...edit!, result: { kind: 'json', value: { created: [2] } } };
  const validate = await planner.next('Make a lock that opens on click', [editResult], signal);
  expect(validate?.name).toBe('validate');
  expect(await planner.next('Make a lock that opens on click', [
    editResult, { ...validate!, result: { kind: 'json', value: { valid: true } } },
  ], signal)).toBeNull();
  expect(requests[0]?.tools).toContainEqual(expect.objectContaining({ name: 'plan_draft' }));
  expect(requests[4]?.tools).toContainEqual(expect.objectContaining({ name: 'review_draft' }));
  expect(requests.at(-1)?.input).toContainEqual(expect.objectContaining({
    call_id: 'bad-review', output: expect.stringContaining('Supply one review status per check'),
  }));
  expect(checklists[1]).toEqual({ ...plan, checks: [{ label: 'Click toggles', status: 'met' }] });
  expect(replies).toEqual([]);
});

it('treats open motion warnings from validate as unmet and blocks review_draft until resolved', async () => {
  const plan = { parts: 'Box', timeline: 'Slide 1s', states: 'Static', checks: ['Smooth slide'] };
  const proposed = (call_id: string, name: string, args: unknown) => ({
    output: [{ type: 'function_call', call_id, name, arguments: JSON.stringify(args) }],
  });
  const replies = [
    proposed('plan', 'plan_draft', plan),
    proposed('val1', 'validate', {}),
    proposed('review-blocked', 'review_draft', { results: ['met'] }),
    proposed('val2', 'validate', {}),
    proposed('review-ok', 'review_draft', { results: ['met'] }),
    { output: [] },
  ];
  const requests: Array<Record<string, unknown>> = [];
  const checklists: Array<{ checks: Array<{ label: string; status: string }> }> = [];
  const planner = new ProviderPlanner('deepseek', [{ name: 'validate', description: 'validate', inputSchema: {} }], {
    key: 'fake-key', model: 'fake-model',
    fetcher: async (_url, request) => {
      requests.push(JSON.parse(String(request?.body)) as Record<string, unknown>);
      return Response.json(replies.shift());
    },
    onChecklist: (checklist) => checklists.push(checklist),
  });
  const signal = new AbortController().signal;
  const val1 = await planner.next('Slide a box', [], signal);
  expect(val1?.name).toBe('validate');
  const h1 = [{
    ...val1!,
    result: { kind: 'json', value: { valid: true, motion: { totalWarnings: 2, warnings: [{ kind: 'linear' }, { kind: 'tiny' }] } } },
  }];
  const val2 = await planner.next('Slide a box', h1, signal);
  expect(val2?.name).toBe('validate');
  expect(checklists.at(-1)?.checks.at(-1)).toEqual({
    label: 'Fix validate motion warnings (2 open)', status: 'unmet',
  });
  expect(requests.at(-1)?.input).toContainEqual(expect.objectContaining({
    call_id: 'review-blocked', output: expect.stringContaining('Fix all motion warnings'),
  }));
  const h2 = [...h1, { ...val2!, result: { kind: 'json', value: { valid: true, motion: { totalWarnings: 0, warnings: [] } } } }];
  expect(await planner.next('Slide a box', h2, signal)).toBeNull();
  expect(checklists.at(-1)?.checks.at(-1)).toEqual({
    label: 'Fix validate motion warnings', status: 'met',
  });
  expect(replies).toEqual([]);
});

it('treats failing quality_report metrics as unmet and blocks review_draft until fixed', async () => {
  const plan = { parts: 'Arm', timeline: 'Wave 1s', states: 'Static', checks: ['Clean joint'] };
  const proposed = (call_id: string, name: string, args: unknown) => ({
    output: [{ type: 'function_call', call_id, name, arguments: JSON.stringify(args) }],
  });
  const replies = [
    proposed('plan', 'plan_draft', plan),
    proposed('q1', 'quality_report', {}),
    proposed('val', 'validate', {}),
    proposed('review-blocked', 'review_draft', { results: ['met'] }),
    proposed('q2', 'quality_report', {}),
    proposed('review-ok', 'review_draft', { results: ['met'] }),
    { output: [] },
  ];
  const requests: Array<Record<string, unknown>> = [];
  const checklists: Array<{ checks: Array<{ label: string; status: string }> }> = [];
  const planner = new ProviderPlanner('deepseek', [
    { name: 'quality_report', description: 'quality_report', inputSchema: {} },
    { name: 'validate', description: 'validate', inputSchema: {} },
  ], {
    key: 'fake-key', model: 'fake-model',
    fetcher: async (_url, request) => {
      requests.push(JSON.parse(String(request?.body)) as Record<string, unknown>);
      return Response.json(replies.shift());
    },
    onChecklist: (checklist) => checklists.push(checklist),
  });
  const signal = new AbortController().signal;
  const q1 = await planner.next('Wave', [], signal);
  expect(q1?.name).toBe('quality_report');
  const h1 = [{
    ...q1!,
    result: { kind: 'json', value: { passed: false, jointGaps: { passed: false }, aliasing: { passed: true }, stillness: { passed: true }, fidelity: null } },
  }];
  const val = await planner.next('Wave', h1, signal);
  expect(val?.name).toBe('validate');
  expect(checklists.at(-1)?.checks.at(-1)).toEqual({
    label: 'Fix quality_report metrics (jointGaps)', status: 'unmet',
  });
  const h2 = [...h1, { ...val!, result: { kind: 'json', value: { valid: true, motion: { totalWarnings: 0, warnings: [] } } } }];
  const q2 = await planner.next('Wave', h2, signal);
  expect(q2?.name).toBe('quality_report');
  expect(requests.at(-1)?.input).toContainEqual(expect.objectContaining({
    call_id: 'review-blocked', output: expect.stringContaining('Fix failing quality_report metrics (jointGaps)'),
  }));
  const h3 = [...h2, {
    ...q2!,
    result: { kind: 'json', value: { passed: true, jointGaps: { passed: true }, aliasing: { passed: true }, stillness: { passed: true }, fidelity: null } },
  }];
  expect(await planner.next('Wave', h3, signal)).toBeNull();
  expect(checklists.at(-1)?.checks.at(-1)).toEqual({
    label: 'Fix quality_report metrics', status: 'met',
  });
  expect(replies).toEqual([]);
});
