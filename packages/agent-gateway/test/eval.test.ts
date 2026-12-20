import { expect, it } from 'vitest';
import { BuiltInPlanner } from '../src/planner.js';
import { CASE_TIMEOUT_MS, evaluate, loadSuite, runCase } from '../eval/runner.js';
import { configureEval, writeReports } from '../eval/report.js';

const suite = loadSuite();

it('scores the 16 fixed P6 prompts against independent Rust WASM checks', async () => {
  const config = configureEval();
  const report = await evaluate(suite, config.planner, config.provider, config.model);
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
}, suite.length * CASE_TIMEOUT_MS + 60_000);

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
  const env = { VBIE_EVAL_PROVIDER: 'deepseek', VBIE_EVAL_OUTPUT: '/tmp/vbie-eval-live',
    DEEPSEEK_API_KEY: 'test-key', VBIE_DEEPSEEK_MODEL: 'deepseek-flash' };
  expect(configureEval(env).provider).toBe('mock');
  expect(() => configureEval({ ...env, VBIE_EVAL_EXPORT: '1' })).toThrow('VBIE_AI_LIVE_ENABLED=1');
  expect(configureEval({ ...env, VBIE_EVAL_EXPORT: '1', VBIE_AI_LIVE_ENABLED: '1' }))
    .toMatchObject({ provider: 'deepseek', model: 'deepseek-flash', output: env.VBIE_EVAL_OUTPUT });
  expect(() => configureEval({ ...env, VBIE_EVAL_EXPORT: '1', VBIE_AI_LIVE_ENABLED: '1', DEEPSEEK_API_KEY: '' }))
    .toThrow('missing a key or model');
  expect(() => configureEval({ ...env, VBIE_EVAL_EXPORT: '1', VBIE_AI_LIVE_ENABLED: '1', VBIE_EVAL_PROVIDER: '9router' }))
    .toThrow('Unknown evaluation provider');
});

it('rejects a button whose pointer states produce identical drawings', async () => {
  const button = loadSuite().find(({ id }) => id === 'button');
  if (!button) throw new Error('missing button case');
  const planner = new BuiltInPlanner();
  const row = await runCase(button, { describe: () => '', async next(prompt, history) {
    if (history.length === 8) return null;
    const call = await planner.next(prompt, history);
    if (call?.name !== 'render_strip') return call;
    const keyedBatch = history.find(({ args }) => Array.isArray(args.commands)
      && args.commands.some((command) => command.op === 'setKeyframe'));
    const { value } = keyedBatch?.result as { value: { created: number[] } };
    return { name: 'apply_commands', args: { commands: value.created.slice(-2).map((id) => ({ op: 'delete', id })) } };
  } });
  expect(row).toMatchObject({ passed: false, valid: true, phase: 'visual' });
});
