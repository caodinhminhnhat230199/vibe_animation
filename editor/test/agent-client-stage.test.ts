import { describe, expect, it, vi } from 'vitest';
import { runAgent, type AgentStageEvent } from '../src/core/agent-client';

const RUN_ID = '12345678-1234-1234-1234-1234567890ab';

describe('Q15 qualityMode client routing', () => {
  it('sends qualityMode for local CLI runs and emits stage events', async () => {
    let sentBody: Record<string, unknown> | undefined;
    const stages: AgentStageEvent[] = [];
    const lines = [
      JSON.stringify({ type: 'plan', runId: RUN_ID, text: 'Claude quality plan' }),
      JSON.stringify({ type: 'stage', runId: RUN_ID, stage: 'build', model: 'claude-sonnet-5-5', effort: 'medium' }),
      JSON.stringify({ type: 'stage', runId: RUN_ID, stage: 'review', model: 'claude-opus-5-5', effort: 'high' }),
      JSON.stringify({ type: 'done', runId: RUN_ID, steps: 0 }),
    ].join('\n') + '\n';
    const fetcher = vi.fn<typeof fetch>().mockImplementation(async (_url, init) => {
      sentBody = JSON.parse(String(init?.body)) as Record<string, unknown>;
      return new Response(new ReadableStream({
        start(controller) {
          controller.enqueue(new TextEncoder().encode(lines));
          controller.close();
        },
      }), { status: 200 });
    });

    await runAgent({
      url: 'http://127.0.0.1:8787',
      prompt: 'Animate mascot',
      tools: ['validate'],
      deepseek: {
        local: 'claude',
        model: 'claude-sonnet-5-5',
        effort: 'medium',
        qualityMode: true,
        apiKey: '',
        references: [],
      },
      signal: new AbortController().signal,
      execute: () => ({ kind: 'json', value: {} }),
      onStage: (stage) => stages.push(stage),
      fetcher,
    });

    expect(sentBody).toMatchObject({ provider: 'claude', model: 'claude-sonnet-5-5', qualityMode: true });
    expect(stages).toEqual([
      { stage: 'build', model: 'claude-sonnet-5-5', effort: 'medium' },
      { stage: 'review', model: 'claude-opus-5-5', effort: 'high' },
    ]);
  });
});
