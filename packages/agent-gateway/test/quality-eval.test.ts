import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import type { CliProvider } from '../src/cli-agents.js';
import type { CliAgent } from '../src/cli-planner.js';
import type { Planner } from '../src/planner.js';
import {
  compareToBaseline,
  loadQualityBaseline,
  loadQualitySuite,
  qualityReferences,
  runQualityCase,
  withLiveCliPlanner,
  writeQualityReport,
} from '../eval/quality.js';

const suite = loadQualitySuite();
const baseline = loadQualityBaseline();
const CASES = ['pink-character', 'padlock', 'neon-button', 'svg-logo', 'style-pixel', 'style-hand-drawn', 'style-vector'];

describe('Q16 quality evaluation suite', () => {
  it('loads every case including the non-flat pink character and SVG logo', () => {
    expect(suite.map((c) => c.id)).toEqual(CASES);
    const pinkRefs = qualityReferences(suite[0]!);
    expect(pinkRefs).toHaveLength(1);
    expect(pinkRefs[0]!.isSvg).toBe(false);
    expect(Buffer.from(pinkRefs[0]!.bytes).subarray(0, 4).toString('hex')).toBe('89504e47');
    const svgRefs = qualityReferences(suite[3]!);
    expect(svgRefs[0]!.isSvg).toBe(true);
    expect(Buffer.from(svgRefs[0]!.bytes).toString('utf8')).toContain('<svg');
  });

  it('honors VBIE_EVAL_PINK_CHARACTER override including SVG detection', () => {
    const dir = mkdtempSync(join(tmpdir(), 'vbie-q16-override-'));
    try {
      const svgPath = join(dir, 'custom.svg');
      writeFileSync(svgPath, '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"></svg>');
      const refs = qualityReferences(suite[0]!, { VBIE_EVAL_PINK_CHARACTER: svgPath });
      expect(refs[0]!.path).toBe(svgPath);
      expect(refs[0]!.isSvg).toBe(true);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('runs offline with fake planners across every case including SVG import and fidelity', async () => {
    const idlePlanner: Planner = { describe: () => 'idle', next: async () => null };
    const results = [];
    for (const test of suite) results.push(await runQualityCase(test, idlePlanner));
    expect(results.map((r) => r.id)).toEqual(CASES);
    expect(results[0]!.metrics.fidelityDistance).not.toBeNull();
    expect(results[2]!.metrics.fidelityDistance).toBeNull();
    expect(results[3]!.metrics.fidelityDistance).toBeNull();
    expect(compareToBaseline(results, baseline)).toEqual([]);

    // Exercise import_reference_svg path on svg-logo with a fake planner.
    let done = false;
    const svgPlanner: Planner = {
      describe: () => 'svg-import',
      next: async () => {
        if (done) return null;
        done = true;
        return { name: 'import_reference_svg', args: { referenceIndex: 0, name: 'Logo' } };
      },
    };
    const svgResult = await runQualityCase(suite[3]!, svgPlanner);
    expect(svgResult.steps).toBe(1);
    expect(svgResult.error).toBeUndefined();
    expect(svgResult.checks.find((c) => c.check === 'valid')?.passed).toBe(true);

    // Exercise pink-character non-flat check via analyze_reference.
    let analyzed = false;
    let isFlat: unknown;
    const analyzePlanner: Planner = {
      describe: () => 'analyze',
      next: async (_prompt, history) => {
        if (analyzed) {
          const val = (history[0]?.result as { value?: { flatArt?: unknown } } | undefined)?.value;
          isFlat = val?.flatArt;
          return null;
        }
        analyzed = true;
        return { name: 'analyze_reference', args: { referenceIndex: 0, colors: 8 } };
      },
    };
    await runQualityCase(suite[0]!, analyzePlanner);
    expect(isFlat).toBe(false);
  });

  it('rejects invalid or SVG referenceIndex on reference and quality_report calls', async () => {
    const errors: Array<unknown> = [];
    const calls = [
      { name: 'analyze_reference', args: { referenceIndex: 99, colors: 8 } },
      { name: 'quality_report', args: { referenceIndex: 0 } }, // svg-logo is SVG
    ];
    let idx = 0;
    const badRefPlanner: Planner = {
      describe: () => 'bad-ref',
      next: async (_prompt, history) => {
        if (idx > 0) errors.push((history.at(-1)?.result as { value?: { error?: unknown } } | undefined)?.value?.error);
        const next = calls[idx++];
        return next ?? null;
      },
    };
    await runQualityCase(suite[3]!, badRefPlanner);
    expect(errors).toHaveLength(2);
    expect(String(errors[0])).toContain('Invalid referenceIndex');
    expect(String(errors[1])).toContain('raster reference');
  });

  it('serves MCP over HTTP in withLiveCliPlanner and cleans up properly', async () => {
    const observed: { init?: unknown; tools?: number; badToken?: number; badMethod?: number; callOk?: boolean } = {};
    const fakeAgent: CliAgent = {
      label: 'fake-cli',
      async run(launch) {
        const initRes = await fetch(launch.mcpUrl, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: {} }),
        });
        observed.init = initRes.status;
        const listRes = await fetch(launch.mcpUrl, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/list' }),
        });
        const listJson = await listRes.json() as { result?: { tools?: unknown[] } };
        observed.tools = listJson.result?.tools?.length;
        const badTokenRes = await fetch(launch.mcpUrl.replace(/[0-9a-f]+$/, '0'.repeat(48)), { method: 'POST' });
        observed.badToken = badTokenRes.status;
        const badMethodRes = await fetch(launch.mcpUrl, { method: 'GET' });
        observed.badMethod = badMethodRes.status;
        const callRes = await fetch(launch.mcpUrl, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'validate', arguments: {} } }),
        });
        const callJson = await callRes.json() as { result?: { content?: Array<{ text?: string }> } };
        observed.callOk = callJson.result?.content?.[0]?.text?.includes('valid') ?? false;
      },
    };
    const result = await withLiveCliPlanner(
      'claude',
      suite[0]!,
      (planner) => runQualityCase(suite[0]!, planner),
      process.env,
      fakeAgent,
    );
    expect(result.steps).toBe(1);
    expect(observed).toEqual({ init: 200, tools: 47, badToken: 404, badMethod: 405, callOk: true });
  });

  it('flags regressions >10%, null/non-finite transitions, escapes markdown, and shows errors', () => {
    const regressed = [
      {
        id: 'pink|character',
        steps: 3,
        error: 'boom `here`',
        checks: [],
        metrics: {
          checklistScore: 0.25, // >10% lower than 0.3333
          jointMinAlpha: 180, // >10% lower than 255
          aliasingScore: 0.05, // > 0 baseline
          stillnessRatio: Number.NaN, // non-finite
          fidelityDistance: null, // dropped from 441.7
          motionWarnings: 2, // > 0 baseline
        },
      },
      {
        id: 'neon-button',
        steps: 1,
        checks: [],
        metrics: {
          checklistScore: 0.14, // within 10% of 0.1429 -> OK
          jointMinAlpha: 229.5, // exact 10% boundary of 255 -> OK
          aliasingScore: 0,
          stillnessRatio: 0,
          fidelityDistance: null,
          motionWarnings: 0,
        },
      },
    ];
    const customBaseline = {
      cases: {
        ...baseline.cases,
        'pink|character': baseline.cases['pink-character']!,
      },
    };
    const dir = mkdtempSync(join(tmpdir(), 'vbie-q16-'));
    try {
      const found = writeQualityReport(regressed, dir, 'fake`model', customBaseline);
      expect(found.map((r) => `${r.caseId}.${r.metric}`)).toEqual([
        'pink|character.checklistScore',
        'pink|character.jointMinAlpha',
        'pink|character.aliasingScore',
        'pink|character.stillnessRatio',
        'pink|character.fidelityDistance',
        'pink|character.motionWarnings',
      ]);
      const json = JSON.parse(readFileSync(join(dir, 'eval-quality.json'), 'utf8')) as { model: string; regressions: unknown[] };
      const md = readFileSync(join(dir, 'eval-quality.md'), 'utf8');
      expect(json.model).toBe('fake`model');
      expect(json.regressions).toHaveLength(6);
      expect(md).toContain('# V4 quality evaluation');
      expect(md).toContain('## Regressions (> 10%)');
      expect(md).toContain('pink\\|character');
      expect(md).toContain("boom 'here'");
      expect(md).toContain("Model `fake'model`");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

const live = process.env.VBIE_EVAL_LIVE as CliProvider | undefined;
const LIVE_PROVIDERS = new Set<CliProvider>(['claude', 'codex', 'gemini']);
it.runIf(live !== undefined && LIVE_PROVIDERS.has(live))('runs quality suite live with CLI agent', async () => {
  const results = [];
  for (const test of suite) {
    results.push(await withLiveCliPlanner(live!, test, (planner) => runQualityCase(test, planner)));
  }
  writeQualityReport(
    results,
    process.env.VBIE_EVAL_OUTPUT ?? fileURLToPath(new URL('docs/agent-v4/eval', new URL('../../../', import.meta.url))),
    live!,
    baseline,
  );
}, 4 * 128 * 180_000);
