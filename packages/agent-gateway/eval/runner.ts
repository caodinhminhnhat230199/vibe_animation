import { readFileSync } from 'node:fs';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { imageAllowed, MAX_RESULT_BODY, MAX_RUN_RESULT_BYTES, MAX_STEPS, PLANNER_TIMEOUT_MS } from '../src/gateway.js';
import type { Exchange, Planner } from '../src/planner.js';
import type { ProviderName } from '../src/providers.js';
import { score, type Case, type Score } from './score.js';

export type Provider = 'mock' | ProviderName;
export interface Result extends Score { id: string; prompt: string; valid: boolean; steps: number }

export const CASE_TIMEOUT_MS = MAX_STEPS * PLANNER_TIMEOUT_MS;

const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const block = { version: 1 as const, selection: [], view: { x: 0, y: 0, zoom: 1 } };

export function loadSuite(): Case[] {
  return JSON.parse(readFileSync(new URL('./suite.json', import.meta.url), 'utf8')) as Case[];
}

async function draft(core: EditorCore, planner: Planner, prompt: string, selection: number[], history: Exchange[]): Promise<boolean> {
  const allowed = new Set(core.toolDefinitions().map(({ name }) => name));
  const signal = AbortSignal.timeout(CASE_TIMEOUT_MS);
  let resultBytes = 0;
  for (let step = 0; step < MAX_STEPS; step++) {
    signal.throwIfAborted();
    const stepSignal = AbortSignal.any([signal, AbortSignal.timeout(PLANNER_TIMEOUT_MS)]);
    let call;
    try {
      call = await planner.next(prompt, history, stepSignal);
      stepSignal.throwIfAborted();
    } catch (error) {
      if (error instanceof Error && error.message === 'mockSelectOneLayer') return true;
      throw error;
    }
    if (!call) return false;
    if (!allowed.has(call.name) || !imageAllowed(call.name, call.args)) throw new Error('toolLimit');
    const raw = core.callTool(call.name, call.args, selection);
    const result = raw.kind === 'png' ? { kind: 'png', base64: Buffer.from(raw.bytes).toString('base64') } : raw;
    const bytes = Buffer.byteLength(JSON.stringify({ result }));
    resultBytes += bytes;
    if (bytes > MAX_RESULT_BODY || resultBytes > MAX_RUN_RESULT_BYTES) throw new Error('resultLimit');
    history.push({ ...call, result });
  }
  throw new Error('stepLimit');
}

export async function runCase(test: Case, planner: Planner): Promise<Result> {
  const core = await EditorCore.create(readFileSync(wasm));
  const history: Exchange[] = [];
  const result = (valid: boolean, score: Score): Result =>
    ({ id: test.id, prompt: test.prompt, valid, steps: history.length, ...score });
  try {
    const selection: number[] = [];
    let expected: string | undefined;
    if (test.check === 'rename' || test.check === 'no-selection') {
      const parent = core.artboard();
      if (!parent) throw new Error('missingArtboard');
      const [, target] = core.apply([
        { op: 'addShape', parentId: parent.id, kind: 'rect', rect: [8, 8, 50, 50] },
        { op: 'addShape', parentId: parent.id, kind: 'ellipse', rect: [64, 64, 50, 50] },
      ]);
      if (test.check === 'rename' && target !== undefined) {
        selection.push(target);
        core.apply([{ op: 'set', id: target, key: 'name', value: test.label }]);
        expected = core.saveJson(block);
        core.undo();
      }
    }
    const before = core.saveJson(block);
    const frame = core.renderFrame(128, 128);
    core.begin();
    let rejected: boolean;
    try {
      rejected = await draft(core, planner, test.prompt, selection, history);
    } catch {
      return result(core.validate().valid, { passed: false, phase: 'tool' });
    }
    const valid = core.validate().valid;
    if (!valid) return result(false, { passed: false, phase: 'validation' });
    if (test.check === 'no-selection') {
      const passed = core.saveJson(block) === before && (rejected || history.some(({ name }) => name === 'get_selection'));
      return result(true, { passed, phase: passed ? 'passed' : 'structural' });
    }
    if (rejected) return result(true, { passed: false, phase: 'tool' });
    core.commit();
    return result(true, score(core, test, { expected, after: core.saveJson(block), frame }));
  } finally {
    core.free();
  }
}

export async function evaluate(suite: Case[], planner: () => Planner, provider: Provider, model?: string) {
  const cases: Result[] = [];
  for (const test of suite) cases.push(await runCase(test, planner()));
  function counts(negative: boolean) {
    const rows = cases.filter((_, index) => (suite[index]?.check === 'no-selection') === negative);
    return { passed: rows.filter(({ passed }) => passed).length, total: rows.length };
  }
  const drafts = counts(false);
  return { provider, model, drafts: { ...drafts, rate: drafts.passed / drafts.total }, negative: counts(true),
    invalidDocuments: cases.filter(({ valid }) => !valid).length, cases };
}
