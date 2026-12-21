/**
 * V4 quality evaluation suite (Q16): reference-based cases scored by `quality_report`,
 * `validate` motion warnings, and the brief checklist, with >10% baseline regression flagging.
 * Live CLI runs are opt-in via `VBIE_EVAL_LIVE=claude|codex|gemini`.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { resolve } from 'node:path';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { cliAgent, type CliProvider } from '../src/cli-agents.js';
import { CliPlanner } from '../src/cli-planner.js';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { handleMcp } from '../src/mcp.js';
import type { Exchange, Planner } from '../src/planner.js';
import { DEEPSEEK_INSTRUCTIONS, DRAFT_REVIEW_INSTRUCTIONS } from '../src/providers.js';
import { scoreBrief, type BriefCase, type CheckResult } from './brief-score.js';

const root = new URL('../../../', import.meta.url);
const wasm = new URL('editor/src/wasm/vbie_editor_wasm_bg.wasm', root);
const REFERENCE_TOOLS = new Set(['trace_reference', 'import_reference_parts', 'analyze_reference', 'import_reference_svg']);
export const QUALITY_STEP_LIMIT = 128;

export interface QualityMetrics {
  checklistScore: number;
  jointMinAlpha: number;
  aliasingScore: number;
  stillnessRatio: number;
  fidelityDistance: number | null;
  motionWarnings: number;
}

export interface QualityResult {
  id: string;
  steps: number;
  error?: string;
  checks: CheckResult[];
  metrics: QualityMetrics;
}

export interface QualityBaseline {
  cases: Record<string, QualityMetrics>;
}

export interface MetricRegression {
  caseId: string;
  metric: keyof QualityMetrics;
  baseline: number;
  current: number;
  direction: 'higher' | 'lower';
}

export function loadQualitySuite(): BriefCase[] {
  return JSON.parse(readFileSync(new URL('./quality-suite.json', import.meta.url), 'utf8')) as BriefCase[];
}

export function loadQualityBaseline(): QualityBaseline {
  return JSON.parse(readFileSync(new URL('./baseline-quality.json', import.meta.url), 'utf8')) as QualityBaseline;
}

export const qualityPrompt = (test: BriefCase) => test.prompt ?? readFileSync(new URL(test.promptFile ?? '', root), 'utf8');

function resolveRefPath(path: string, env = process.env): string {
  if (path.endsWith('pink-character.png') && env.VBIE_EVAL_PINK_CHARACTER) {
    return env.VBIE_EVAL_PINK_CHARACTER;
  }
  return new URL(path, root).pathname;
}

export function qualityReferences(test: BriefCase, env = process.env): Array<{ path: string; isSvg: boolean; bytes: Uint8Array }> {
  return test.references.map((path) => {
    const resolved = resolveRefPath(path, env);
    return { path: resolved, isSvg: path.toLowerCase().endsWith('.svg'), bytes: readFileSync(resolved) };
  });
}

function readMetrics(core: EditorCore, refs: ReturnType<typeof qualityReferences>, checks: CheckResult[]): QualityMetrics {
  const checklistScore = checks.length ? checks.filter((c) => c.passed).length / checks.length : 1;
  const stillRef = refs.find((r) => !r.isSvg);
  const rawQuality = stillRef
    ? core.referenceTool('quality_report', { width: 128, height: 128 }, stillRef.bytes)
    : core.callTool('quality_report', { width: 128, height: 128 }, []);
  const report = (rawQuality.kind === 'json' ? rawQuality.value : {}) as Record<string, unknown>;
  const jointGaps = (report.jointGaps ?? {}) as { minAlpha?: unknown };
  const aliasing = (report.aliasing ?? {}) as { score?: unknown };
  const stillness = (report.stillness ?? {}) as { stillFrames?: unknown; totalIntervals?: unknown };
  const fidelity = report.fidelity as { distance?: unknown } | null | undefined;
  const totalIntervals = typeof stillness.totalIntervals === 'number' && stillness.totalIntervals > 0 ? stillness.totalIntervals : 0;
  const stillFrames = typeof stillness.stillFrames === 'number' ? stillness.stillFrames : 0;
  const val = core.callTool('validate', {}, []);
  const valObj = (val.kind === 'json' ? val.value : {}) as { motion?: { totalWarnings?: unknown; warnings?: unknown[] } };
  const motionWarnings = typeof valObj.motion?.totalWarnings === 'number'
    ? valObj.motion.totalWarnings
    : (Array.isArray(valObj.motion?.warnings) ? valObj.motion.warnings.length : 0);

  return {
    checklistScore: Math.round(checklistScore * 10_000) / 10_000,
    jointMinAlpha: typeof jointGaps.minAlpha === 'number' ? jointGaps.minAlpha : 255,
    aliasingScore: typeof aliasing.score === 'number' ? aliasing.score : 0,
    stillnessRatio: totalIntervals > 0 ? Math.round((stillFrames / totalIntervals) * 10_000) / 10_000 : 0,
    fidelityDistance: fidelity && typeof fidelity.distance === 'number' ? fidelity.distance : null,
    motionWarnings,
  };
}

export async function runQualityCase(test: BriefCase, planner: Planner, env = process.env): Promise<QualityResult> {
  const core = await EditorCore.create(readFileSync(wasm));
  const refs = qualityReferences(test, env);
  const history: Exchange[] = [];
  const prompt = qualityPrompt(test);
  let error: string | undefined;
  try {
    for (let step = 0; step < QUALITY_STEP_LIMIT; step++) {
      const call = await planner.next(prompt, history, AbortSignal.timeout(180_000));
      if (!call) break;
      let result: unknown;
      try {
        const index = call.args.referenceIndex;
        const ref = typeof index === 'number' ? refs[index] : undefined;
        const cleanArgs = Object.fromEntries(Object.entries(call.args).filter(([k]) => k !== 'referenceIndex'));
        const raw = REFERENCE_TOOLS.has(call.name) && ref
          ? core.referenceTool(call.name, cleanArgs, ref.bytes)
          : call.name === 'quality_report' && ref && !ref.isSvg
            ? core.referenceTool(call.name, cleanArgs, ref.bytes)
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
    const metrics = readMetrics(core, refs, checks);
    return { id: test.id, steps: history.length, error, checks, metrics };
  } finally {
    core.free();
  }
}

const HIGHER_IS_BETTER: ReadonlyArray<keyof QualityMetrics> = ['checklistScore', 'jointMinAlpha'];
const LOWER_IS_BETTER: ReadonlyArray<keyof QualityMetrics> = ['aliasingScore', 'stillnessRatio', 'fidelityDistance', 'motionWarnings'];

/** Flags any metric that regressed by more than 10% compared to the committed baseline. */
export function compareToBaseline(results: readonly QualityResult[], baseline: QualityBaseline): MetricRegression[] {
  const regressions: MetricRegression[] = [];
  for (const result of results) {
    const base = baseline.cases[result.id];
    if (!base) continue;
    for (const metric of HIGHER_IS_BETTER) {
      const b = base[metric];
      const c = result.metrics[metric];
      if (typeof b === 'number' && typeof c === 'number' && b > 0 && c < b * 0.9) {
        regressions.push({ caseId: result.id, metric, baseline: b, current: c, direction: 'higher' });
      }
    }
    for (const metric of LOWER_IS_BETTER) {
      const b = base[metric];
      const c = result.metrics[metric];
      if (typeof b === 'number' && typeof c === 'number') {
        const regressed = b > 0 ? c > b * 1.1 : c > 0;
        if (regressed) {
          regressions.push({ caseId: result.id, metric, baseline: b, current: c, direction: 'lower' });
        }
      }
    }
  }
  return regressions;
}

export function writeQualityReport(
  results: readonly QualityResult[],
  dir: string,
  model: string,
  baseline?: QualityBaseline,
): MetricRegression[] {
  const regressions = baseline ? compareToBaseline(results, baseline) : [];
  mkdirSync(dir, { recursive: true });
  writeFileSync(resolve(dir, 'eval-quality.json'), JSON.stringify({ model, results, regressions }, null, 2) + '\n');
  const rows = results.map((r) => {
    const m = r.metrics;
    return `| ${r.id} | ${(m.checklistScore * 100).toFixed(0)}% | ${m.jointMinAlpha} | ${m.aliasingScore.toFixed(4)} | ${(m.stillnessRatio * 100).toFixed(0)}% | ${m.fidelityDistance ?? '—'} | ${m.motionWarnings} | ${r.steps} |`;
  });
  const lines = [
    '# V4 quality evaluation', '',
    `Model \`${model}\``, '',
    '| Case | Checklist | Joint alpha | Aliasing | Stillness | Fidelity dist | Motion warns | Steps |',
    '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |',
    ...rows,
  ];
  if (regressions.length > 0) {
    lines.push('', '## Regressions (> 10%)', ...regressions.map((r) =>
      `- \`${r.caseId}.${r.metric}\`: ${r.baseline} → ${r.current} (expected ${r.direction})`));
  }
  writeFileSync(resolve(dir, 'eval-quality.md'), lines.join('\n') + '\n');
  return regressions;
}

/** Opt-in live CLI harness for `VBIE_EVAL_LIVE=claude|codex|gemini`. */
export async function withLiveCliPlanner<T>(
  provider: CliProvider,
  test: BriefCase,
  run: (planner: Planner) => Promise<T>,
  env = process.env,
): Promise<T> {
  const refs = qualityReferences(test, env);
  let planner: CliPlanner | undefined;
  const server = createServer(async (req, res) => {
    if (!planner || req.url !== `/mcp/${planner.token}`) {
      res.writeHead(404);
      res.end();
      return;
    }
    await handleMcp(req, res, planner.mcp);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;
  try {
    planner = new CliPlanner(cliAgent(provider), [...CORE_TOOL_DEFINITIONS], {
      instructions: `${DEEPSEEK_INSTRUCTIONS}${DRAFT_REVIEW_INSTRUCTIONS}`,
      mcpUrl: (token) => `http://127.0.0.1:${port}/mcp/${token}`,
      references: refs.map((r) => r.isSvg
        ? { image: 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=', format: 'svg' as const }
        : { image: `data:image/${r.path.toLowerCase().endsWith('.png') ? 'png' : 'jpeg'};base64,${r.bytes.toString('base64')}` }),
    });
    return await run(planner);
  } finally {
    planner?.close();
    await new Promise<void>((resolve) => server.close(() => resolve()));
  }
}
