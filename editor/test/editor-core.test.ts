import { existsSync, readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import { EditorError } from '../src/core/types';

const fixtures = new URL('../../fixtures/', import.meta.url);
const wasmUrl = new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_editor_wasm.js', import.meta.url));
const bounce = () => new Uint8Array(readFileSync(new URL('bounce.vbie.json', fixtures)));
const make = () => EditorCore.create(readFileSync(wasmUrl));

// Without the WASM build the suite skips locally but runs (and fails) in CI.
describe.skipIf(!built && !process.env.CI)('EditorCore', () => {
  let core: EditorCore;
  beforeEach(async () => {
    core = await make();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    core.free();
  });

  it('queries_and_undo_through_the_bridge', () => {
    core.open(bounce());
    expect(core.tree()).toEqual({ id: 1, type: 'Artboard', name: 'Main', children: [{ id: 2, type: 'Shape', name: 'Box', children: [] }] });
    expect(core.bounds([2])!.aabb).toEqual([50, 15, 100, 50]);
    const rev = core.revision;
    expect(core.apply([{ op: 'set', id: 2, key: 'x', value: 110 }])).toEqual([]);
    expect(core.revision).toBe(rev + 1);
    expect(core.bounds([2])!.aabb[0]).toBe(60);
    expect(core.undo()).toBe(true);
  });

  it('errors_carry_code_and_message', () => {
    core.open(bounce());
    let err: unknown;
    try {
      core.apply([{ op: 'set', id: 99, key: 'x', value: 1 }]);
    } catch (e) {
      err = e;
    }
    expect(err).toBeInstanceOf(EditorError);
    expect((err as EditorError).code).toBe('unknownId');
    expect((err as EditorError).message).toBe('unknown object 99');
  });

  it('draw_list_matches_the_golden', () => {
    core.open(bounce());
    expect(Buffer.from(core.drawList(0))).toEqual(readFileSync(new URL('golden/bounce/t0000.bin', fixtures)));
  });

  it('subscribe_fires_on_document_change_only', () => {
    core.open(bounce());
    let n = 0;
    core.subscribe(() => n++);
    core.apply([{ op: 'set', id: 2, key: 'x', value: 110 }]);
    expect(n).toBe(1);
    core.tree();
    core.begin();
    expect(n).toBe(1);
    core.rollback();
    const [rev, gen] = [core.revision, core.generation];
    core.open(bounce());
    expect(n).toBe(2);
    expect(core.revision).toBeGreaterThan(rev);
    expect(core.generation).toBeGreaterThan(gen);
  });

  it('save_json_carries_the_block', () => {
    core.open(bounce());
    const block = { version: 1 as const, selection: [2], view: { x: 1, y: 2, zoom: 3 } };
    const text = core.saveJson(block);
    expect(text).toContain('"editor": {"selection":[2],"version":1,"view":{"x":1,"y":2,"zoom":3}}');
    core.open(new TextEncoder().encode(text));
    expect(core.editorBlock()).toEqual(block);
  });

  it('throwing_listener_is_logged_not_rethrown', () => {
    core.open(bounce());
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    let n = 0;
    core.subscribe(() => {
      throw new Error('boom');
    });
    core.subscribe(() => n++);
    expect(core.apply([{ op: 'set', id: 2, key: 'x', value: 110 }])).toEqual([]);
    expect(n).toBe(1);
    expect(log).toHaveBeenCalledOnce();
  });

  it('failed_init_is_not_cached', async () => {
    vi.resetModules(); // a fresh bridge and wasm-bindgen module, nothing initialised yet
    const { EditorCore: Fresh } = await import('../src/core/editor-core');
    await expect(Fresh.create(new Uint8Array([0, 1, 2, 3]))).rejects.toThrow();
    const fresh = await Fresh.create(readFileSync(wasmUrl));
    expect(fresh.tree()?.type).toBe('Artboard');
    fresh.free();
  });
});
