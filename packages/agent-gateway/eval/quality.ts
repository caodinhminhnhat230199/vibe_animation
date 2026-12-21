/**
 * V4 quality evaluation suite (Q16): reference-based cases scored by `quality_report`,
 * `validate` motion warnings, and the brief checklist, with >10% baseline regression flagging.
 * Live CLI runs are opt-in via `VBIE_EVAL_LIVE=claude|codex|gemini`.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { cliAgent, type CliProvider } from '../src/cli-agents.js';
import { CliPlanner, type CliAgent } from '../src/cli-planner.js';
import { CORE_TOOL_DEFINITIONS } from '../src/core-tools.generated.js';
import { body, HttpError, json } from '../src/http.js';
import { mcpReply } from '../src/mcp.js';
import type { Exchange, Planner } from '../src/planner.js';
import { DEEPSEEK_INSTRUCTIONS, DRAFT_REVIEW_INSTRUCTIONS } from '../src/providers.js';
import { scoreBrief, type BriefCase, type CheckResult } from './brief-score.js';

const root = new URL('../../../', import.meta.url);
const wasm = new URL('editor/src/wasm/vbie_editor_wasm_bg.wasm', root);
const REFERENCE_TOOLS = new Set(['trace_reference', 'import_reference_parts', 'rig_character', 'analyze_reference', 'import_reference_svg']);
const MAX_MCP_BODY = 1024 * 1024;
const SVG_PLACEHOLDER_PNG = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';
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
  baseline: number | null;
  current: number | null;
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
  return fileURLToPath(new URL(path, root));
}

function detectImageMime(bytes: Uint8Array, path: string): 'image/png' | 'image/jpeg' {
  if (bytes.length >= 4 && bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) {
    return 'image/png';
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return 'image/jpeg';
  }
  throw new Error(`Unsupported raster reference format for ${path}; expected PNG or JPEG.`);
}

export function qualityReferences(test: BriefCase, env = process.env): Array<{ path: string; isSvg: boolean; bytes: Buffer }> {
  return test.references.map((path) => {
    const resolved = resolveRefPath(path, env);
    return { path: resolved, isSvg: resolved.toLowerCase().endsWith('.svg'), bytes: readFileSync(resolved) };
  });
}

function requireFinite(value: unknown, label: string): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw new Error(`Missing or invalid metric field: ${label}`);
  }
  return value;
}

function readMetrics(core: EditorCore, refs: ReturnType<typeof qualityReferences>, checks: CheckResult[]): QualityMetrics {
  const checklistScore = checks.length ? checks.filter((c) => c.passed).length / checks.length : 1;
  // For multi-reference cases (e.g. padlock), measure fidelity against the primary (first) still image.
  const stillRef = refs.find((r) => !r.isSvg);
  const rawQuality = stillRef
    ? core.referenceTool('quality_report', { width: 128, height: 128 }, stillRef.bytes)
    : core.callTool('quality_report', { width: 128, height: 128 }, []);
  if (rawQuality.kind !== 'json') {
    throw new Error(`quality_report returned unexpected result kind: ${rawQuality.kind}`);
  }
  const report = rawQuality.value as Record<string, unknown>;
  if (typeof report.error === 'string') {
    throw new Error(`quality_report failed: ${report.error}`);
  }
  const jointGaps = (report.jointGaps ?? {}) as { minAlpha?: unknown };
  const aliasing = (report.aliasing ?? {}) as { score?: unknown };
  const stillness = (report.stillness ?? {}) as { stillFrames?: unknown; totalIntervals?: unknown };
  const fidelity = report.fidelity as { distance?: unknown } | null | undefined;
  const totalIntervals = typeof stillness.totalIntervals === 'number' && Number.isFinite(stillness.totalIntervals) && stillness.totalIntervals > 0
    ? stillness.totalIntervals
    : 0;
  const stillFrames = typeof stillness.stillFrames === 'number' && Number.isFinite(stillness.stillFrames)
    ? stillness.stillFrames
    : 0;
  const fidelityDistance = stillRef
    ? requireFinite(fidelity?.distance, 'fidelity.distance')
    : (fidelity === null || fidelity === undefined ? null : requireFinite(fidelity.distance, 'fidelity.distance'));

  const val = core.callTool('validate', {}, []);
  if (val.kind !== 'json') {
    throw new Error(`validate returned unexpected result kind: ${val.kind}`);
  }
  const valObj = val.value as { error?: unknown; motion?: { totalWarnings?: unknown; warnings?: unknown[] } };
  if (typeof valObj.error === 'string') {
    throw new Error(`validate failed: ${valObj.error}`);
  }
  const motionWarnings = typeof valObj.motion?.totalWarnings === 'number' && Number.isFinite(valObj.motion.totalWarnings)
    ? valObj.motion.totalWarnings
    : (Array.isArray(valObj.motion?.warnings) ? valObj.motion.warnings.length : 0);

  return {
    checklistScore: Math.round(checklistScore * 10_000) / 10_000,
    jointMinAlpha: requireFinite(jointGaps.minAlpha, 'jointGaps.minAlpha'),
    aliasingScore: requireFinite(aliasing.score, 'aliasing.score'),
    stillnessRatio: totalIntervals > 0 ? Math.round((stillFrames / totalIntervals) * 10_000) / 10_000 : 0,
    fidelityDistance,
    motionWarnings,
  };
}

function dispatchToolCall(
  core: EditorCore,
  refs: ReturnType<typeof qualityReferences>,
  name: string,
  args: Record<string, unknown>,
): unknown {
  const hasRefIndex = args.referenceIndex !== undefined;
  if (hasRefIndex && (REFERENCE_TOOLS.has(name) || name === 'quality_report')) {
    const index = args.referenceIndex;
    if (typeof index !== 'number' || !Number.isInteger(index) || index < 0 || index >= refs.length) {
      return { kind: 'json', value: { error: `Invalid referenceIndex: ${String(index)}` } };
    }
    const ref = refs[index]!;
    if (name === 'quality_report' && ref.isSvg) {
      return { kind: 'json', value: { error: 'quality_report fidelity requires a raster reference, not SVG.' } };
    }
    const cleanArgs = Object.fromEntries(Object.entries(args).filter(([k]) => k !== 'referenceIndex'));
    const raw = core.referenceTool(name, cleanArgs, ref.bytes);
    return raw.kind === 'png' ? { kind: 'png', base64: Buffer.from(raw.bytes).toString('base64') } : raw;
  }
  const raw = core.callTool(name, args, []);
  return raw.kind === 'png' ? { kind: 'png', base64: Buffer.from(raw.bytes).toString('base64') } : raw;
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
        result = dispatchToolCall(core, refs, call.name, call.args);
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
    let metrics: QualityMetrics;
    try {
      metrics = readMetrics(core, refs, checks);
    } catch (failure) {
      const msg = failure instanceof Error ? failure.message : String(failure);
      error = error ? `${error}; ${msg}` : msg;
      metrics = {
        checklistScore: checks.length ? Math.round((checks.filter((c) => c.passed).length / checks.length) * 10_000) / 10_000 : 1,
        jointMinAlpha: 0,
        aliasingScore: 1,
        stillnessRatio: 1,
        fidelityDistance: null,
        motionWarnings: 0,
      };
    }
    return { id: test.id, steps: history.length, error, checks, metrics };
  } finally {
    core.free();
  }
}

const HIGHER_IS_BETTER: ReadonlyArray<keyof QualityMetrics> = ['checklistScore', 'jointMinAlpha'];
const LOWER_IS_BETTER: ReadonlyArray<keyof QualityMetrics> = ['aliasingScore', 'stillnessRatio', 'fidelityDistance', 'motionWarnings'];

/** Flags any metric that regressed by more than 10% (or became null/non-finite) compared to the baseline. */
export function compareToBaseline(results: readonly QualityResult[], baseline: QualityBaseline): MetricRegression[] {
  const regressions: MetricRegression[] = [];
  for (const result of results) {
    const base = baseline.cases[result.id];
    if (!base) continue;
    for (const metric of HIGHER_IS_BETTER) {
      const b = base[metric];
      const c = result.metrics[metric];
      if (typeof b === 'number' && (c === null || !Number.isFinite(c) || (b > 0 && c < b * 0.9))) {
        regressions.push({ caseId: result.id, metric, baseline: b, current: c, direction: 'higher' });
      }
    }
    for (const metric of LOWER_IS_BETTER) {
      const b = base[metric];
      const c = result.metrics[metric];
      if (typeof b === 'number') {
        if (c === null || !Number.isFinite(c)) {
          regressions.push({ caseId: result.id, metric, baseline: b, current: c, direction: 'lower' });
          continue;
        }
        const regressed = b > 0 ? c > b * 1.1 : b === 0 ? c > 0 : c > b + Math.abs(b) * 0.1;
        if (regressed) {
          regressions.push({ caseId: result.id, metric, baseline: b, current: c, direction: 'lower' });
        }
      }
    }
  }
  return regressions;
}

function mdCell(text: string): string {
  return text.replace(/[\r\n]+/g, ' ').replace(/\|/g, '\\|').replace(/`/g, "'");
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
    return `| ${mdCell(r.id)} | ${(m.checklistScore * 100).toFixed(0)}% | ${m.jointMinAlpha} | ${m.aliasingScore.toFixed(4)} | ${(m.stillnessRatio * 100).toFixed(0)}% | ${m.fidelityDistance ?? '—'} | ${m.motionWarnings} | ${r.steps} | ${mdCell(r.error ?? '—')} |`;
  });
  const lines = [
    '# V4 quality evaluation', '',
    `Model \`${mdCell(model)}\``, '',
    '| Case | Checklist | Joint alpha | Aliasing | Stillness | Fidelity dist | Motion warns | Steps | Error |',
    '| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |',
    ...rows,
  ];
  if (regressions.length > 0) {
    lines.push('', '## Regressions (> 10%)', ...regressions.map((r) =>
      `- \`${mdCell(r.caseId)}.${r.metric}\`: ${r.baseline ?? 'null'} → ${r.current ?? 'null'} (expected ${r.direction})`));
  }
  writeFileSync(resolve(dir, 'eval-quality.md'), lines.join('\n') + '\n');
  return regressions;
}

/** Opt-in live CLI harness for `VBIE_EVAL_LIVE=claude|codex|gemini`. Accepts an optional fake `agent` for tests. */
export async function withLiveCliPlanner<T>(
  provider: CliProvider,
  test: BriefCase,
  run: (planner: Planner, mcpUrl: string) => Promise<T>,
  env = process.env,
  agent?: CliAgent,
): Promise<T> {
  const refs = qualityReferences(test, env);
  let planner: CliPlanner | undefined;
  const server = createServer((req, res) => {
    void (async () => {
      try {
        if (!planner || req.url !== `/mcp/${planner.token}`) throw new HttpError(404, 'notFound');
        if (req.method !== 'POST') throw new HttpError(405, 'methodNotAllowed');
        const { value } = await body(req, MAX_MCP_BODY);
        const reply = await mcpReply(value, planner.mcp);
        if (reply) json(res, 200, reply);
        else {
          res.writeHead(202);
          res.end();
        }
      } catch (failure) {
        if (res.headersSent || res.writableEnded) {
          res.destroy();
          return;
        }
        if (failure instanceof HttpError) {
          json(res, failure.status, { error: failure.code });
        } else {
          json(res, 500, { error: failure instanceof Error ? failure.message : String(failure) });
        }
      }
    })();
  });
  await new Promise<void>((resolveListen, rejectListen) => {
    server.once('error', rejectListen);
    server.listen(0, '127.0.0.1', () => {
      server.removeListener('error', rejectListen);
      resolveListen();
    });
  });
  const { port } = server.address() as AddressInfo;
  try {
    planner = new CliPlanner(agent ?? cliAgent(provider), [...CORE_TOOL_DEFINITIONS], {
      instructions: `${DEEPSEEK_INSTRUCTIONS}${DRAFT_REVIEW_INSTRUCTIONS}`,
      mcpUrl: (token) => `http://127.0.0.1:${port}/mcp/${token}`,
      references: refs.map((r) => r.isSvg
        ? { image: SVG_PLACEHOLDER_PNG, format: 'svg' as const }
        : { image: `data:${detectImageMime(r.bytes, r.path)};base64,${Buffer.from(r.bytes).toString('base64')}` }),
    });
    return await run(planner, `http://127.0.0.1:${port}/mcp/${planner.token}`);
  } finally {
    planner?.close();
    server.closeAllConnections?.();
    await new Promise<void>((resolveClose) => server.close(() => resolveClose()));
  }
}
