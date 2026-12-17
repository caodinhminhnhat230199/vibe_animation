import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { BuiltInPlanner, type Planner } from '../src/planner.js';
import { ProviderPlanner } from '../src/providers.js';
import type { evaluate, Provider } from './runner.js';

interface Config { provider: Provider; planner: () => Planner; model?: string; output?: string }

export function configureEval(env = process.env): Config {
  if (env.VBIE_EVAL_EXPORT !== '1') return { provider: 'mock', planner: () => new BuiltInPlanner() };
  const output = env.VBIE_EVAL_OUTPUT;
  const provider = env.VBIE_EVAL_PROVIDER ?? 'mock';
  if (provider === 'mock') return { provider, planner: () => new BuiltInPlanner(), output: output ?? mkdtempSync(join(tmpdir(), 'vbie-eval-')) };
  if (provider !== 'openai' && provider !== 'anthropic' && provider !== 'gemini') throw new Error('Unknown evaluation provider');
  if (env.VBIE_AI_LIVE_ENABLED !== '1' || !output) {
    throw new Error('Live evaluation requires VBIE_AI_LIVE_ENABLED=1 and an explicit VBIE_EVAL_OUTPUT');
  }
  const name = provider.toUpperCase();
  const key = env[`${name}_API_KEY`];
  const model = env[`VBIE_${name}_MODEL`];
  if (!key || !model) throw new Error('Evaluation provider is missing a key or model');
  return { provider, model, output, planner: () => new ProviderPlanner(provider, [...CORE_TOOL_DEFINITIONS], { key, model }) };
}

export function writeReports(report: Awaited<ReturnType<typeof evaluate>>, dir: string): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(resolve(dir, 'eval.json'), JSON.stringify(report, null, 2) + '\n');
  const { provider, drafts, negative, invalidDocuments, cases } = report;
  const lines = [
    '# P6 first-draft evaluation', '',
    `Provider \`${provider}\``, '',
    `- Design drafts passed ${drafts.passed}/${drafts.total} (${(drafts.rate * 100).toFixed(1)}%)`,
    `- Missing-selection checks passed ${negative.passed}/${negative.total}`,
    `- Invalid documents ${invalidDocuments}`, '',
    '| Case | Prompt | Result | Tool calls | Draw calls | Draw list bytes |',
    '| --- | --- | --- | ---: | ---: | ---: |',
    ...cases.map((row) => `| ${row.id} | ${row.prompt} | ${row.phase} | ${row.steps} | ${row.drawCalls ?? '—'} | ${row.drawListBytes ?? '—'} |`),
  ];
  writeFileSync(resolve(dir, 'eval.md'), lines.join('\n') + '\n');
  console.log(`Evaluation reports written to ${resolve(dir)}`);
}
