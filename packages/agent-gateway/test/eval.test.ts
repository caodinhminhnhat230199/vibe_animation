import { expect, it } from 'vitest';
import { BuiltInPlanner } from '../src/planner.js';
import { evaluate, loadSuite, runCase } from '../eval/runner.js';
import { configureEval, writeReports } from '../eval/report.js';

it('scores the 16 fixed P6 prompts against independent Rust WASM checks', async () => {
  const config = configureEval();
  const report = await evaluate(loadSuite(), config.planner, config.provider, config.model);
  if (config.output) writeReports(report, config.output);
  expect(report.cases).toHaveLength(16);
  expect(report.drafts.total).toBe(15);
  expect(report.negative.total).toBe(1);
  if (config.provider === 'mock') {
    expect(report.cases.filter((row) => !row.passed)).toEqual([]);
    expect(report.drafts).toEqual({ passed: 15, total: 15, rate: 1 });
    expect(report.negative.passed).toBe(1);
    expect(report.invalidDocuments).toBe(0);
    expect(report.drafts.rate).toBeGreaterThan(0.5);
  }
}, 5 * 60_000);

it('rejects a valid draft that draws the wrong geometry', async () => {
  const [shape] = loadSuite().filter(({ id }) => id === 'ellipse-icon');
  if (!shape) throw new Error('missing ellipse case');
  const row = await runCase({ ...shape, prompt: 'Draw a rectangle' }, new BuiltInPlanner());
  expect(row).toMatchObject({ passed: false, valid: true, phase: 'structural' });
});

it('rejects a claimed animation whose keyframes are outside the visible artboard', async () => {
  const [bounce] = loadSuite();
  if (!bounce) throw new Error('missing bounce case');
  const planner = new BuiltInPlanner();
  const row = await runCase(bounce, { describe: () => '', async next(prompt, history) {
    const call = await planner.next(prompt, history);
    if (call?.name === 'create_shape') return { ...call, args: { ...call.args, rect: [900, 80, 120, 120] } };
    if (call?.name === 'render_strip') return null; // claim success without the planner's self-check
    return call;
  } });
  expect(row).toMatchObject({ passed: false, valid: true, phase: 'visual' });
});

it('requires a dedicated evaluation command and explicit live opt-in', () => {
  const env = { VBIE_EVAL_PROVIDER: 'openai', VBIE_EVAL_OUTPUT: '/tmp/vbie-eval-live',
    OPENAI_API_KEY: 'test-key', VBIE_OPENAI_MODEL: 'test-model' };
  expect(configureEval(env).provider).toBe('mock');
  expect(() => configureEval({ ...env, VBIE_EVAL_EXPORT: '1' })).toThrow('VBIE_AI_LIVE_ENABLED=1');
  expect(configureEval({ ...env, VBIE_EVAL_EXPORT: '1', VBIE_AI_LIVE_ENABLED: '1' }))
    .toMatchObject({ provider: 'openai', model: 'test-model', output: env.VBIE_EVAL_OUTPUT });
});
