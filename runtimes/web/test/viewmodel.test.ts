import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const wasmUrl = new URL('../src/wasm/vbie_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_wasm.js', import.meta.url));
const load = () => import('../src/bridge/wasm');

const FIXTURE = JSON.stringify({
  format: 'vbie',
  version: { major: 1, minor: 8 },
  minRuntime: { major: 1, minor: 8 },
  objects: [
    { type: 'ViewModel', id: 10, name: 'VM' },
    { type: 'ViewModelProperty', id: 11, parentId: 10, name: 'count', vmKind: 'number', numberValue: 2 },
    { type: 'ViewModelProperty', id: 12, parentId: 10, name: 'on', vmKind: 'boolean', boolDefault: true },
    { type: 'ViewModelProperty', id: 13, parentId: 10, name: 'label', vmKind: 'string', stringValue: 'OK' },
    { type: 'ViewModelProperty', id: 14, parentId: 10, name: 'tint', vmKind: 'color', colorDefault: '#FF102030' },
    { type: 'ViewModelProperty', id: 15, parentId: 10, name: 'ping', vmKind: 'trigger' },
    { type: 'Artboard', id: 1, name: 'Main', width: 100, height: 100, viewModelId: 10 },
  ],
});

describe.skipIf(!built)('WasmInstance ViewModel API', () => {
  it('reads and updates number, bool, string, color, trigger', async () => {
    const { ensureWasm, WasmFile, WasmInstance } = await load();
    await ensureWasm(readFileSync(wasmUrl));
    const file = WasmFile.load(new TextEncoder().encode(FIXTURE));
    const inst = new WasmInstance(file, undefined, undefined);

    const props = JSON.parse(inst.vm_properties());
    expect(props).toHaveLength(5);
    expect(props[2]).toMatchObject({ name: 'label', kind: 'string', value: 'OK' });

    expect(inst.vm_set_number('count', 9)).toBe(true);
    expect(inst.vm_get_number('count')).toBe(9);
    expect(inst.vm_set_bool('on', false)).toBe(true);
    expect(inst.vm_get_bool('on')).toBe(false);
    expect(inst.vm_set_string('label', 'PRO')).toBe(true);
    expect(inst.vm_get_string('label')).toBe('PRO');
    expect(inst.vm_set_color('tint', 0xffaa00bb)).toBe(true);
    expect(inst.vm_get_color('tint')).toBe(0xffaa00bb);
    expect(inst.vm_fire_trigger('ping')).toBe(true);

    inst.free();
    file.free();
  });
});
