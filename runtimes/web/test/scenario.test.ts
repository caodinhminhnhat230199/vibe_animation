// Scenario conformance (plan Call 12): replays every fixtures/scenarios/*.json on the WASM
// instance with the Rust runner's protocol and compares each frame with the Rust goldens.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { POINTER_KIND } from '../src/api/pointer';
import { debugDump, decode } from '../src/render/decode';

const fixtures = new URL('../../../fixtures/', import.meta.url);
const wasmUrl = new URL('../src/wasm/vbie_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_wasm.js', import.meta.url));
const load = () => import('../src/bridge/wasm'); // only imported when the build exists
type Wasm = Awaited<ReturnType<typeof load>>;

// eslint-disable-next-line @typescript-eslint/no-explicit-any -- scenario JSON, checked by the runner
type Json = any;

/** Every `fixtures/scenarios/*.json`, sorted, like the Rust runner. */
const names = readdirSync(new URL('scenarios/', fixtures))
  .filter((f) => f.endsWith('.json'))
  .map((f) => f.slice(0, -5))
  .sort();
const scenario = (name: string): Json => JSON.parse(readFileSync(new URL(`scenarios/${name}.json`, fixtures), 'utf8'));

const FIT: Record<string, number> = { contain: 0, cover: 1, fill: 2 };

function num(v: unknown, what: string): number {
  if (typeof v !== 'number') throw new Error(`${what}: number required`);
  return v;
}

/** Runs one action; `false` when the instance refused it. Strict like the Rust runner. */
function act(inst: InstanceType<Wasm['WasmInstance']>, a: Json): boolean {
  const xy = (k: string) => (typeof a[k] === 'number' ? a[k] : 0);
  if (typeof a.pointer === 'string') {
    if (!Object.hasOwn(POINTER_KIND, a.pointer)) throw new Error(`pointer kind ${a.pointer}`);
    return inst.pointer(POINTER_KIND[a.pointer as keyof typeof POINTER_KIND], xy('x'), xy('y'));
  }
  if (typeof a.setBool === 'string') {
    if (typeof a.value !== 'boolean') throw new Error(`setBool ${a.setBool}: bool value required`);
    return inst.set_bool(a.setBool, a.value);
  }
  if (typeof a.setNumber === 'string') return inst.set_number(a.setNumber, num(a.value, `setNumber ${a.setNumber}`));
  if (typeof a.fireTrigger === 'string') return inst.fire_trigger(a.fireTrigger);
  if (typeof a.key === 'string') return inst.key(a.key, typeof a.down === 'boolean' ? a.down : true);
  throw new Error(`unknown action ${JSON.stringify(a)}`);
}

/** Expected events of a step, as parsed objects (name and payload required). */
function want(list: Json = []): { name: string; payload: string }[] {
  return list.map((e: Json) => {
    if (typeof e.name !== 'string' || typeof e.payload !== 'string') throw new Error(`bad event ${JSON.stringify(e)}`);
    return { name: e.name, payload: e.payload };
  });
}

/** The protocol: frame 00 after creation, then one per step, each drawn after `invalidate_paths`; every drain is checked. */
function run(w: Wasm, name: string, s: Json): Uint8Array[] {
  const file = w.WasmFile.load(readFileSync(new URL(s.fixture, fixtures)));
  const inst = new w.WasmInstance(file, s.artboard ?? undefined, s.stateMachine ?? undefined);
  try {
    const fit = FIT[s.view.fit];
    if (fit === undefined) throw new Error(`fit ${s.view.fit}`);
    const [width, height] = [num(s.view.width, 'view.width'), num(s.view.height, 'view.height')];
    const frame = () => {
      inst.invalidate_paths();
      return w.drawListView(inst, width, height, fit).slice(); // the view dies at the next WASM call
    };
    const drain = (expected: Json, at: string) => expect(JSON.parse(inst.events()), at).toEqual(want(expected));
    const out = [frame()];
    drain(s.initialEvents, `${name} 00`);
    s.steps.forEach((step: Json, i0: number) => {
      const i = i0 + 1;
      for (const a of step.actions ?? []) expect(act(inst, a), `${name} step ${i}: ${JSON.stringify(a)} failed`).toBe(true);
      inst.advance(typeof step.advance === 'number' ? step.advance : 0); // like Rust: as_f64().unwrap_or(0)
      out.push(frame());
      drain(step.events, `${name} step ${i}`);
    });
    return out;
  } finally {
    inst.free();
    file.free();
  }
}

async function wasm(): Promise<Wasm> {
  const w = await load();
  await w.ensureWasm(readFileSync(wasmUrl));
  return w;
}

describe.skipIf(!built)('scenario', () => {
  it('scenarios_include_button', () => expect(names).toContain('button'));

  it.each(names)('scenario_matches_rust_goldens %s', async (name) => {
    const frames = run(await wasm(), name, scenario(name));
    const dir = new URL(`golden-scenario/${name}/`, fixtures);
    // Exactly NN.{bin,png,txt} per frame, like the Rust runner: no stale or missing golden.
    const files = frames.flatMap((_, i) => ['bin', 'png', 'txt'].map((x) => `${String(i).padStart(2, '0')}.${x}`));
    expect(readdirSync(dir).sort()).toEqual(files.sort());
    frames.forEach((bytes, i) => {
      const nn = String(i).padStart(2, '0');
      expect(debugDump(decode(bytes)), `${name}/${nn}.txt`).toBe(readFileSync(new URL(`${nn}.txt`, dir), 'utf8'));
      expect(Buffer.from(bytes).equals(readFileSync(new URL(`${nn}.bin`, dir))), `${name}/${nn}.bin`).toBe(true);
    });
  });

  it('a_wrong_event_fails_the_runner', async () => {
    const s = scenario('button');
    s.steps[3].events = []; // step 4 is the press
    const w = await wasm();
    expect(() => run(w, 'button', s)).toThrow(/button step 4\b/);
  });
});
