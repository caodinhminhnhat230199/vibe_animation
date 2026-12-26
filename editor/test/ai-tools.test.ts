import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { EDITS } from '../src/app/agent-tool-text';
import { EditorCore } from '../src/core/editor-core';

const wasmUrl = new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl);
const make = () => EditorCore.create(readFileSync(wasmUrl));

describe.skipIf(!built && !process.env.CI)('agent tool bridge', () => {
  it('shares the tool catalog and executes one draft with one undo', async () => {
    const core = await make();
    try {
      const names = core.toolDefinitions().map((d) => d.name);
      expect(names).toHaveLength(46);
      expect(names).toContain('quality_report');
      expect(names).toContain('mesh_image_part');
      expect(names).toContain('rig_character');
      expect(names).toContain('verify_motion');
      expect(names).toContain('import_reference_svg');
      expect(names).toContain('analyze_reference');
      expect(names).toContain('import_svg');
      expect(names).toContain('import_figma');
      expect(names).toContain('clone_subtree');
      expect(names).toContain('layout_nodes');
      expect(names).toContain('render_state_machine');
      expect(names).toContain('animate_preset');
      // A tool that edits but is missing from EDITS is not replayed when a variant is shown again.
      const reads = /^(get|render|query|measure|validate|verify|analyze)_|^validate$|_report$/;
      expect(names.filter((n) => !reads.test(n)).sort()).toEqual([...Object.keys(EDITS), 'apply_commands'].filter((n) => n !== 'apply_saved_motion').sort());
      core.begin();
      expect(core.callTool('create_shape', { parentId: 1, kind: 'rect', rect: [0, 0, 40, 40] }))
        .toEqual({ kind: 'json', value: { created: [2] } });
      expect(core.callTool('get_selection', {}, [2, 99])).toEqual({ kind: 'json', value: { ids: [2] } });
      expect(core.queryNodes({ nameContains: 'rectangle' })).toHaveLength(1);
      expect(core.callTool('import_svg', {
        svg: '<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle cx="10" cy="10" r="6"/></svg>',
        name: 'Imported vector',
      })).toMatchObject({ kind: 'json', value: { report: { paths: 1 } } });
      expect(core.queryNodes({ nameContains: 'Imported vector' })).toHaveLength(1);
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
