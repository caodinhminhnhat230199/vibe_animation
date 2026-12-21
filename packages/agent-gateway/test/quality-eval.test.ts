import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { CliProvider } from '../src/cli-agents.js';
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

describe('Q16 quality evaluation suite', () => {
  it('loads all four reference cases including the non-flat pink character and SVG logo', () => {
    expect(suite.map((c) => c.id)).toEqual(['pink-character', 'padlock', 'neon-button', 'svg-logo']);
    const pinkRefs = qualityReferences(suite[0]!);
    expect(pinkRefs).toHaveLength(1);
    expect(pinkRefs[0]!.isSvg).toBe(false);
    expect(pinkRefs[0]!.bytes.subarray(0, 4).toString('hex')).toBe('89504e47');
    const svgRefs = qualityReferences(suite[3]!);
    expect(svgRefs[0]!.isSvg).toBe(true);
    expect(svgRefs[0]!.bytes.toString('utf8')).toContain('<svg');
  });

  it('runs offline with fake planners across all 4 cases including SVG import and fidelity', async () => {
    const idlePlanner: Planner = { next: async () => null };
    const results = [];
    for (const test of suite) results.push(await runQualityCase(test, idlePlanner));
    expect(results.map((r) => r.id)).toEqual(['pink-character', 'padlock', 'neon-button', 'svg-logo']);
    expect(results[0]!.metrics.fidelityDistance).not.toBeNull();
    expect(results[2]!.metrics.fidelityDistance).toBeNull();
    expect(results[3]!.metrics.fidelityDistance).toBeNull();
    expect(compareToBaseline(results, baseline)).toEqual([]);

    // Exercise import_reference_svg path on svg-logo with a fake planner.
    let done = false;
    const svgPlanner: Planner = {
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

  it('flags regressions greater than 10% and writes json/markdown reports', async () => {
    const regressed = [
      {
        id: 'pink-character',
        steps: 3,
        checks: [],
        metrics: {
          checklistScore: 0.25, // >10% lower than 0.3333
          jointMinAlpha: 180, // >10% lower than 255
          aliasingScore: 0.05, // > 0 baseline
          stillnessRatio: 0,
          fidelityDistance: 441.7,
          motionWarnings: 2, // > 0 baseline
        },
      },
      {
        id: 'neon-button',
        steps: 1,
        checks: [],
        metrics: {
          checklistScore: 0.14, // within 10% of 0.1429 -> OK
          jointMinAlpha: 240, // within 10% of 255 -> OK
          aliasingScore: 0,
          stillnessRatio: 0,
          fidelityDistance: null,
          motionWarnings: 0,
        },
      },
    ];
    const dir = mkdtempSync(join(tmpdir(), 'vbie-q16-'));
    try {
      const found = writeQualityReport(regressed, dir, 'fake-model', baseline);
      expect(found.map((r) => `${r.caseId}.${r.metric}`)).toEqual([
        'pink-character.checklistScore',
        'pink-character.jointMinAlpha',
        'pink-character.aliasingScore',
        'pink-character.motionWarnings',
      ]);
      const json = JSON.parse(readFileSync(join(dir, 'eval-quality.json'), 'utf8')) as { model: string; regressions: unknown[] };
      const md = readFileSync(join(dir, 'eval-quality.md'), 'utf8');
      expect(json.model).toBe('fake-model');
      expect(json.regressions).toHaveLength(4);
      expect(md).toContain('# V4 quality evaluation');
      expect(md).toContain('## Regressions (> 10%)');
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
    process.env.VBIE_EVAL_OUTPUT ?? new URL('docs/agent-v4/eval', new URL('../../../', import.meta.url)).pathname,
    live!,
    baseline,
  );
}, 4 * 128 * 180_000);
