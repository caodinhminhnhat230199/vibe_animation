import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';

const wasmUrl = new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl);
const make = () => EditorCore.create(readFileSync(wasmUrl));

describe.skipIf(!built && !process.env.CI)('agent tool bridge', () => {
  it('shares 17 definitions and executes one draft with one undo', async () => {
    const core = await make();
    try {
      expect(core.toolDefinitions().map((d) => d.name)).toHaveLength(17);
      core.begin();
      expect(core.callTool('create_shape', { parentId: 1, kind: 'rect', rect: [0, 0, 40, 40] }))
        .toEqual({ kind: 'json', value: { created: [2] } });
      expect(core.callTool('get_selection', {}, [2, 99])).toEqual({ kind: 'json', value: { ids: [2] } });
      expect(core.queryNodes({ nameContains: 'rectangle' })).toHaveLength(1);
      expect(core.validate().valid).toBe(true);
      expect(core.perfReport().drawListBytes).toBeGreaterThan(0);
      const frame = core.callTool('render_frame', { width: 12, height: 8 });
      expect(frame.kind).toBe('png');
      if (frame.kind === 'png') expect(Array.from(frame.bytes.slice(0, 4))).toEqual([137, 80, 78, 71]);
      expect(Array.from(core.renderStrip({ from: 0, to: 0, count: 2, width: 12, height: 8 }).slice(0, 4)))
        .toEqual([137, 80, 78, 71]);
      core.commit();
      expect(core.undo()).toBe(true);
      expect(core.tree()?.children).toHaveLength(0);
      expect(core.undo()).toBe(false);
    } finally {
      core.free();
    }
  });

  it('bounds raw tool JSON and preserves typed errors', async () => {
    const core = await make();
    try {
      expect(() => core.callTool('query_nodes', { nameContains: 'x'.repeat(1024 * 1024) }))
        .toThrow(RangeError);
      expect(() => core.callTool('get_selection', {}, Array<number>(1025).fill(1)))
        .toThrow(RangeError);
      expect(() => core.callTool('unknown_tool', {})).toThrow('unknown tool unknown_tool');
    } finally {
      core.free();
    }
  });
});
