import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { BuiltInPlanner, type Exchange } from '../src/planner.js';

const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
describe.skipIf(!existsSync(wasm) && !process.env.CI)('offline planner with real Rust editor core', () => {
  it.each([
    ['Animate a bouncing ball', 'Bounce'],
    ['Make a spinning star', 'Spin'],
    ['Create a pulsing circle', 'Pulse'],
    ['Slide in a card', 'Slide'],
    ['Fade a rectangle', 'Fade'],
  ])('creates and checks %s inside one draft transaction', async (prompt, name) => {
    const core = await EditorCore.create(readFileSync(wasm));
    const history: Exchange[] = [];
    const planner = new BuiltInPlanner();
    try {
      core.begin();
      for (let step = 0; step < 12; step++) {
        const call = await planner.next(prompt, history, new AbortController().signal);
        if (!call) break;
        const result = core.callTool(call.name, call.args);
        history.push({ ...call, result: result.kind === 'png'
          ? { kind: 'png', base64: Buffer.from(result.bytes).toString('base64') } : result });
      }
      expect(history.map((entry) => entry.name)).toEqual([
        'create_shape', 'apply_commands', 'add_keyframes', 'set_interpolation',
        'render_strip', 'validate', 'perf_report',
      ]);
      expect(core.validate().valid).toBe(true);
      expect(core.animations().map((animation) => animation.name)).toEqual([name]);
      const animation = core.animations()[0];
      if (!animation) throw new Error('missing animation');
      const start = core.renderFrame(128, 128, { animation: animation.id, time: 0 });
      const middle = core.renderFrame(128, 128, { animation: animation.id, time: 0.5 });
      expect(Buffer.compare(Buffer.from(start), Buffer.from(middle))).not.toBe(0);
      core.commit();
      expect(core.undo()).toBe(true);
      expect(core.tree()?.children).toHaveLength(0);
    } finally { core.free(); }
  });
});
