/** Checklist scoring for hard briefs (V3 D1): each check reads the document through core tools. */
import type { EditorCore } from '../../../editor/src/core/editor-core.js';

export type BriefCheck =
  | { kind: 'valid' | 'loop' | 'trim' | 'toggle' | 'interactive' | 'smooth' }
  | { kind: 'parts'; names: string[] }
  | { kind: 'animations'; min: number };
export interface BriefCase { id: string; prompt?: string; promptFile?: string; references: string[]; checks: BriefCheck[] }
export interface CheckResult { check: string; passed: boolean; detail?: string }

type Json = Record<string, unknown>;
const json = (core: EditorCore, name: string, args: Json = {}): unknown => {
  const result = core.callTool(name, args, []);
  return result.kind === 'json' ? result.value : null;
};
const list = (value: unknown): Json[] => (Array.isArray(value) ? value : []) as Json[];

function machines(core: EditorCore): Json[] {
  return list(json(core, 'get_state_machines'));
}

/** Two animation states joined both ways by interruptible transitions, a bool input and a listener that sets it. */
function toggles(machine: Json): boolean {
  const transitions = list(machine.layers).flatMap((layer) => list(layer.transitions));
  const both = transitions.some((t) => t.interruptible === true && transitions.some((back) =>
    back.interruptible === true && back.from === t.to && back.to === t.from));
  const bool = list(machine.inputs).some((input) => input.type === 'bool');
  const listens = list(machine.listeners).length > 0;
  return both && bool && listens;
}

function smooth(core: EditorCore): CheckResult {
  const machine = machines(core)[0];
  const input = list(machine?.inputs)[0];
  if (!machine || !input) return { check: 'smooth', passed: false, detail: 'no state machine input to drive' };
  const set = (value: unknown) => ({ kind: input.type === 'trigger' ? 'fireTrigger' : input.type === 'number' ? 'setNumber' : 'setBool', name: input.name, value });
  const step = (dt: number) => ({ kind: 'advance', dt });
  const steps = [step(0.1), set(true), step(0.08), step(0.08), set(false), step(0.08), set(true), step(0.08), step(0.08),
    step(0.2), set(false), step(0.08), step(0.08), step(0.2)];
  const report = json(core, 'verify_motion', { machine: machine.name, steps, width: 240, height: 240 }) as Json | null;
  const jumps = list(report?.jumps);
  return { check: 'smooth', passed: report !== null && jumps.length === 0, detail: report ? `${jumps.length} jumps` : 'verify_motion failed' };
}

export function scoreBrief(core: EditorCore, checks: BriefCheck[]): CheckResult[] {
  const summary = json(core, 'get_document_summary') as Json | null;
  const animations = list(summary?.animations);
  const text = JSON.stringify(summary ?? {});
  return checks.map((check): CheckResult => {
    switch (check.kind) {
      case 'valid': return { check: 'valid', passed: core.validate().valid };
      case 'parts': {
        const missing = check.names.filter((name) => list(json(core, 'query_nodes', { nameContains: name })).length === 0
          && !text.toLowerCase().includes(`"text":"${name.toLowerCase()}`));
        return { check: 'parts', passed: missing.length === 0, detail: missing.length ? `missing ${missing.join(', ')}` : undefined };
      }
      case 'animations': return { check: 'animations', passed: animations.length >= check.min, detail: `${animations.length}` };
      case 'loop': return { check: 'loop', passed: animations.some((a) => a.loop === 'loop' || a.loop === 'pingPong') };
      case 'trim': return { check: 'trim', passed: text.includes('"TrimPath"') };
      case 'toggle': return { check: 'toggle', passed: machines(core).some(toggles) };
      case 'interactive': return {
        check: 'interactive',
        passed: machines(core).some((m) => list(m.inputs).length > 0
          && list(m.layers).some((layer) => list(layer.transitions).some((t) => t.interruptible === true))),
      };
      case 'smooth': return smooth(core);
    }
  });
}
