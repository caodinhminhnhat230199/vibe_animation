import type { AddressInfo } from 'node:net';
import { afterEach, describe, expect, it } from 'vitest';
import { createGateway } from '../src/gateway.js';
import type { CliAgent, CliLaunch } from '../src/cli-planner.js';
import { selectStrongestModel } from '../src/cli-routing.js';
import { parseCliOptions } from '../src/provider-config.js';
import { AgentSetup } from '../src/setup.js';

const servers: Array<ReturnType<typeof createGateway>> = [];
afterEach(async () => {
  await Promise.all(servers.splice(0).map((s) => new Promise((done) => s.close(done))));
});

describe('Q15 model routing per stage', () => {
  it('validates qualityMode boolean in parseCliOptions', () => {
    expect(parseCliOptions({ provider: 'claude', model: 'claude-sonnet-5-5', qualityMode: true })).toMatchObject({
      provider: 'claude',
      model: 'claude-sonnet-5-5',
      qualityMode: true,
    });
    expect(parseCliOptions({ provider: 'claude', model: '', qualityMode: false })).toMatchObject({
      qualityMode: false,
    });
    expect(parseCliOptions({ provider: 'claude', model: '', qualityMode: 'yes' })).toBeNull();
  });

  it('selects the strongest available model without requiring usage credits', () => {
    const models = [
      { id: 'claude-sonnet-5-5', label: 'Sonnet 5.5', efforts: ['low', 'medium', 'high'] },
      { id: 'claude-fable-5-2', label: 'Fable 5.2', note: 'Requires usage credits', efforts: ['high', 'max'] },
      { id: 'claude-opus-5-5', label: 'Opus 5.5', efforts: ['low', 'medium', 'high', 'max'] },
    ];
    expect(selectStrongestModel('claude', models, 'claude-sonnet-5-5')).toEqual({
      model: 'claude-opus-5-5',
      effort: 'high',
    });
    expect(selectStrongestModel('codex', [{ id: 'gpt-5.2-codex', label: '5.2', efforts: ['medium', 'max'] }], 'gpt-5')).toEqual({
      model: 'gpt-5.2-codex',
      effort: 'max',
    });
    expect(selectStrongestModel('gemini', undefined, 'gemini-2.5-flash')).toEqual({
      model: 'gemini-2.5-flash',
    });
  });

  it('runs build pass, quality_report, and review pass under one runId with stage events', async () => {
    const launches: CliLaunch[] = [];
    const timing = 'Trajectories (norm x,y): centroid (0.00:0.10,0.50->1.00:0.70,0.50)';
    const fakeAgent: CliAgent = {
      label: 'Claude',
      run: async (launch) => {
        launches.push(launch);
        if (launches.length === 1) {
          launch.onDelta({ channel: 'assistant', text: 'Built arm rig with 2 bones.' });
        }
      },
    };
    const fakeSetup = new AgentSetup(async (cmd, args) => {
      if (cmd === 'claude' && args[0] === '--version') return { code: 0, output: '1.0.0' };
      if (cmd === 'claude' && args[0] === 'auth') return { code: 0, output: '{"loggedIn":true}' };
      return { code: 1, output: '' };
    });
    const gateway = createGateway(undefined, {
      cliAgent: () => fakeAgent,
      setup: fakeSetup,
      providerEnv: { VBIE_AI_LIVE_ENABLED: '1' },
      logRun: () => {},
    });
    servers.push(gateway);
    await new Promise<void>((resolve) => gateway.listen(0, '127.0.0.1', resolve));
    const { port } = gateway.address() as AddressInfo;
    const base = `http://127.0.0.1:${port}`;
    const res = await fetch(`${base}/v1/agent/byok`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', origin: 'http://localhost:5173' },
      body: JSON.stringify({
        provider: 'claude',
        model: 'claude-sonnet-5-5',
        effort: 'medium',
        qualityMode: true,
        prompt: 'Animate a waving mascot',
        references: [{ image: 'data:image/jpeg;base64,/9j/AAAAAAAA', time: 0, timing }],
        allowedTools: ['quality_report', 'validate'],
      }),
    });
    expect(res.status).toBe(200);
    const reader = res.body!.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    const events: Array<Record<string, unknown>> = [];
    let runId = '';
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const lines = buffer.split('\n');
      buffer = lines.pop()!;
      for (const line of lines) {
        if (!line) continue;
        const event = JSON.parse(line) as Record<string, unknown>;
        events.push(event);
        if (event.type === 'plan') runId = String(event.runId);
        if (event.type === 'tool_call' && event.name === 'quality_report') {
          const upload = await fetch(`${base}/v1/agent/runs/${runId}/results`, {
            method: 'POST',
            headers: { 'content-type': 'application/json', origin: 'http://localhost:5173' },
            body: JSON.stringify({
              callId: event.callId,
              result: { kind: 'json', value: { passed: false, jointGaps: { passed: false, minAlpha: 40 } } },
            }),
          });
          expect(upload.status).toBe(204);
        }
      }
    }

    expect(launches).toHaveLength(2);
    for (const launch of launches) {
      expect(launch.prompt).toContain(timing);
      expect(launch.prompt).toContain('map the normalized trajectories onto moving node/bone x/y keyframes');
    }
    expect(launches[0]?.model).toBe('claude-sonnet-5-5');
    expect(launches[0]?.effort).toBe('medium');
    expect(launches[1]?.model).toBe('claude-opus-5-5');
    expect(launches[1]?.effort).toBe('high');
    expect(launches[1]?.prompt).toContain('Built arm rig with 2 bones.');
    expect(launches[1]?.prompt).toContain('"minAlpha":40');
    expect(launches[0]?.mcpUrl).toBe(launches[1]?.mcpUrl);

    const stages = events.filter((e) => e.type === 'stage');
    expect(stages).toEqual([
      { type: 'stage', runId, stage: 'build', model: 'claude-sonnet-5-5', effort: 'medium' },
      { type: 'stage', runId, stage: 'review', model: 'claude-opus-5-5', effort: 'high' },
    ]);
    expect(events.every((e) => e.runId === runId)).toBe(true);
    expect(events.at(-1)).toMatchObject({ type: 'done', runId, steps: 1 });
  });
});
