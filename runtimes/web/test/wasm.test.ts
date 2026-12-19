import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { debugDump, decode } from '../src/render/decode';

const fixtures = new URL('../../../fixtures/', import.meta.url);
const wasmUrl = new URL('../src/wasm/vbie_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_wasm.js', import.meta.url));
const load = () => import('../src/bridge/wasm'); // only imported when the build exists

describe.skipIf(!built)('drawListView', () => {
  it('view_matches_golden_and_decode_survives_next_draw', async () => {
    const { drawListView, ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(readFileSync(new URL('bounce.vbie.json', fixtures)));
    const inst = new WasmInstance(file, undefined, undefined);
    inst.advance(0.5);
    const view = drawListView(inst, 200, 200, 0);
    expect(Buffer.from(view).equals(readFileSync(new URL('golden/bounce/t0500.bin', fixtures)))).toBe(true);
    const cmds = decode(view);
    inst.advance(0.25);
    drawListView(inst, 200, 200, 0); // overwrites the buffer the first view pointed into
    expect(debugDump(cmds)).toBe(readFileSync(new URL('golden/bounce/t0500.txt', fixtures), 'utf8'));
    inst.free();
    file.free();
  });

  it('layout_fit_reflows_to_the_view_aspect_and_restores_the_authored_fit', async () => {
    const { drawListView, ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(readFileSync(new URL('auto-layout.vbie.json', fixtures)));
    const inst = new WasmInstance(file, undefined, undefined);
    try {
      const draw = (fit: number) => debugDump(decode(drawListView(inst, 640, 160, fit)));
      expect(draw(0)).toContain('SAVE\nTRANSFORM 1.000 0.000 0.000 1.000 160.000 0.000');
      const responsive = draw(3);
      expect(responsive).toContain('UPDATE_PATH');
      expect(responsive).toContain('SAVE\nTRANSFORM 1.000 0.000 0.000 1.000 0.000 0.000');
      expect(draw(0)).toContain('SAVE\nTRANSFORM 1.000 0.000 0.000 1.000 160.000 0.000');
    } finally {
      inst.free();
      file.free();
    }
  });

  it('memory_growth_between_calls_never_reuses_a_stale_view', async () => {
    const { drawListView, ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(readFileSync(new URL('bounce.vbie.json', fixtures)));
    const inst = new WasmInstance(file, undefined, undefined);
    inst.advance(0.5);
    const before = drawListView(inst, 200, 200, 0);
    const buf = before.buffer;
    // grow memory with a big input (copied into WASM memory before parsing fails)
    const big = new Uint8Array(32 * 1024 * 1024);
    try {
      WasmFile.load(big); // fails to parse, but copies the input into WASM memory first
    } catch {
      /* expected */
    }
    inst.advance(0.0);
    const after = drawListView(inst, 200, 200, 0);
    expect(buf.byteLength).toBe(0); // growth really happened: the old buffer is detached
    expect(before.byteLength).toBe(0);
    expect(after.buffer).not.toBe(buf);
    expect(after.byteLength).toBeGreaterThan(0);
    expect(debugDump(decode(after))).toContain('FILL');
    inst.free();
    file.free();
  });
});

describe.skipIf(!built)('state machine', () => {
  it('state_machine_methods_round_trip', async () => {
    const { ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(readFileSync(new URL('button.vbie.json', fixtures)));
    const inst = new WasmInstance(file, undefined, 'Button');
    expect(inst.set_bool('hover', true)).toBe(true);
    expect(inst.get_bool('hover')).toBe(true);
    expect(inst.get_number('nope')).toBeUndefined();
    expect(inst.set_number('nope', 1)).toBe(false);
    expect(inst.fire_trigger('success')).toBe(true);
    expect(inst.inputs()).toBe(
      '[{"name":"hover","type":"bool","value":true},{"name":"pressed","type":"bool","value":false},{"name":"success","type":"trigger"}]',
    );
    inst.reset();
    expect(inst.pointer(2, 100, 100)).toBe(false); // no draw yet
    inst.draw(200, 200, 0);
    expect(inst.pointer(2, 100, 100)).toBe(true);
    expect(inst.pointer(9, 0, 0)).toBe(false);
    expect(inst.pointer(0, 100, 100)).toBe(true);
    inst.advance(0.1);
    inst.advance(0.1);
    expect(inst.events()).toContain('{"name":"press","payload":""}');
    expect(inst.events()).toBe('[]');
    expect(inst.get_bool('hover')).toBe(true);
    inst.reset();
    expect(inst.get_bool('hover')).toBe(false);
    inst.free();
    file.free();
  });

  it('constructor_throws_for_an_unknown_state_machine', async () => {
    const { ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(readFileSync(new URL('button.vbie.json', fixtures)));
    expect(() => new WasmInstance(file, undefined, 'Nope')).toThrow('state machine "Nope" not found');
    file.free();
  });

  it('text_set_get_and_reset_round_trip', async () => {
    const { ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const doc = JSON.stringify({
      format: 'vbie',
      version: { major: 1, minor: 2 },
      minRuntime: { major: 1, minor: 2 },
      objects: [
        { type: 'Artboard', id: 1, name: 'Main', width: 200, height: 100 },
        { type: 'Text', id: 2, parentId: 1, name: 'Title', width: 160, height: 40 },
        { type: 'TextRun', id: 3, parentId: 2, name: 'label', text: 'Initial', color: '#FF000000' },
      ],
    });
    const file = WasmFile.load(new TextEncoder().encode(doc));
    const inst = new WasmInstance(file, undefined, undefined);
    expect(inst.get_text('label')).toBe('Initial');
    expect(inst.get_text('missing')).toBeUndefined();
    expect(inst.set_text('label', 'Xin chào')).toBe(true);
    expect(inst.get_text('label')).toBe('Xin chào');
    expect(inst.set_text('missing', 'x')).toBe(false);
    inst.reset();
    expect(inst.get_text('label')).toBe('Initial');
    inst.free();
    file.free();
  });
});
