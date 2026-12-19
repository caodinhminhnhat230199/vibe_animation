/** Hard-brief evaluation (V3 D1): long prompts with reference images, scored by checklist. Live runs use DeepSeek. */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { REFERENCE_DATA_PREFIX } from '../src/deepseek.js';
import type { Exchange, Planner } from '../src/planner.js';
import { ProviderPlanner } from '../src/providers.js';
import { scoreBrief, type BriefCase, type CheckResult } from './brief-score.js';

const root = new URL('../../../', import.meta.url);
const wasm = new URL('editor/src/wasm/vbie_editor_wasm_bg.wasm', root);
const REFERENCE_TOOLS = new Set(['trace_reference', 'import_reference_parts', 'analyze_reference']);
export const HARD_STEP_LIMIT = 128;

export function loadHardSuite(): BriefCase[] {
  return JSON.parse(readFileSync(new URL('./hard-suite.json', import.meta.url), 'utf8')) as BriefCase[];
}

export const briefPrompt = (test: BriefCase) => test.prompt ?? readFileSync(new URL(test.promptFile ?? '', root), 'utf8');
export const referenceBytes = (test: BriefCase) => test.references.map((path) => readFileSync(new URL(path, root)));

export interface HardResult { id: string; steps: number; error?: string; checks: CheckResult[]; score: number }

/** Runs `planner` on one brief against a fresh editor core, then scores the document even after a failure. */
export async function runBrief(test: BriefCase, planner: Planner): Promise<HardResult> {
  const core = await EditorCore.create(readFileSync(wasm));
  const references = referenceBytes(test);
  const history: Exchange[] = [];
  const prompt = briefPrompt(test);
  let error: string | undefined;
  try {
    for (let step = 0; step < HARD_STEP_LIMIT; step++) {
      const call = await planner.next(prompt, history, AbortSignal.timeout(180_000));
      if (!call) break;
      let result: unknown;
      try {
        const index = call.args.referenceIndex;
        const source = typeof index === 'number' ? references[index] : undefined;
        const raw = REFERENCE_TOOLS.has(call.name) && source
          ? core.referenceTool(call.name, Object.fromEntries(Object.entries(call.args).filter(([k]) => k !== 'referenceIndex')), source)
          : core.callTool(call.name, call.args, []);
        result = raw.kind === 'png' ? { kind: 'png', base64: Buffer.from(raw.bytes).toString('base64') } : raw;
      } catch (failure) {
        result = { kind: 'json', value: { error: failure instanceof Error ? failure.message : String(failure) } };
      }
      history.push({ ...call, result });
    }
  } catch (failure) {
    error = failure instanceof Error ? failure.message : String(failure);
  }
  try {
    const checks = scoreBrief(core, test.checks);
    return { id: test.id, steps: history.length, error, checks, score: checks.filter((c) => c.passed).length / checks.length };
  } finally {
    core.free();
  }
}

/** DeepSeek Flash with the brief's references, as the editor sends them. */
export function deepseekPlanner(test: BriefCase, key: string, model = 'deepseek-flash'): Planner {
  return new ProviderPlanner('deepseek', [...CORE_TOOL_DEFINITIONS], {
    key, model, stepLimit: HARD_STEP_LIMIT, reasoningEffort: 'low', renderReview: true,
    references: referenceBytes(test).map((bytes) => ({ image: REFERENCE_DATA_PREFIX + bytes.toString('base64') })),
  });
}

export function writeHardReport(results: HardResult[], dir: string, model: string): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(resolve(dir, 'hard-eval.json'), JSON.stringify({ model, results }, null, 2) + '\n');
  const rows = results.map((r) => `| ${r.id} | ${(r.score * 100).toFixed(0)}% | ${r.steps} | ${r.checks.filter((c) => !c.passed).map((c) => c.check + (c.detail ? ` (${c.detail})` : '')).join(', ') || '—'} | ${r.error ?? '—'} |`);
  writeFileSync(resolve(dir, 'hard-eval.md'), ['# V3 hard-brief evaluation', '', `Model \`${model}\``, '',
    '| Brief | Checklist | Tool calls | Failed checks | Error |', '| --- | ---: | ---: | --- | --- |', ...rows].join('\n') + '\n');
}
