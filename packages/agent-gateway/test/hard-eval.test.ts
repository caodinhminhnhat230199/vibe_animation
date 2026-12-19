import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { scoreBrief } from '../eval/brief-score.js';
import { briefPrompt, deepseekPlanner, loadHardSuite, referenceBytes, runBrief, writeHardReport } from '../eval/hard.js';

const root = new URL('../../../', import.meta.url);
const wasm = readFileSync(new URL('editor/src/wasm/vbie_editor_wasm_bg.wasm', root));
const suite = loadHardSuite();

it('loads the hard briefs with their prompts and reference images', () => {
  expect(suite.map(({ id }) => id)).toEqual(['padlock', 'neon-button', 'loader']);
  expect(briefPrompt(suite[0]!)).toContain('LOCK -> UNLOCK');
  expect(referenceBytes(suite[0]!).map((b) => b.subarray(0, 2).toString('hex'))).toEqual(['ffd8', 'ffd8']);
});

it('scores the hand-built padlock sample as passing every padlock check, and an empty document as failing', async () => {
  const padlock = suite[0]!;
  const sample = await EditorCore.create(wasm);
  sample.open(new Uint8Array(readFileSync(new URL('fixtures/lock-toggle.vbie.json', root))));
  const results = scoreBrief(sample, padlock.checks);
  expect(results.filter((r) => !r.passed)).toEqual([]);
  sample.free();

  const empty = await EditorCore.create(wasm);
  const failed = scoreBrief(empty, padlock.checks).filter((r) => !r.passed).map((r) => r.check);
  expect(failed).toEqual(['parts', 'animations', 'loop', 'trim', 'toggle', 'smooth']);
  empty.free();
});

it('scores the document even when the planner stops early', async () => {
  const result = await runBrief(suite[2]!, { next: async () => null });
  expect(result).toMatchObject({ id: 'loader', steps: 0, error: undefined });
  expect(result.checks.find((c) => c.check === 'valid')?.passed).toBe(true);
  expect(result.score).toBeCloseTo(1 / 6);
});

const key = process.env.DEEPSEEK_API_KEY;
it.runIf(process.env.VBIE_EVAL_HARD === '1' && key)('runs the hard briefs live with DeepSeek', async () => {
  const results = [];
  for (const test of suite) results.push(await runBrief(test, deepseekPlanner(test, key!)));
  writeHardReport(results, process.env.VBIE_EVAL_OUTPUT ?? new URL('docs/agent-v3/eval', root).pathname, 'deepseek-flash');
}, 3 * 128 * 180_000);
