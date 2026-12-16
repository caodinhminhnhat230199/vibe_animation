import { existsSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { EditorCore } from '../../../editor/src/core/editor-core.js';
import { POINTER } from '../../../editor/src/core/types.js';
import { BuiltInPlanner, type Exchange } from '../src/planner.js';

const wasm = new URL('../../../editor/src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);

function openSmallArtboard(core: EditorCore): void {
  core.open(Buffer.from(JSON.stringify({ format: 'vbie', version: { major: 1, minor: 0 },
    minRuntime: { major: 1, minor: 0 }, objects: [{ type: 'Artboard', id: 42, name: 'Small', width: 20, height: 20 }],
  })));
}
async function runDraft(core: EditorCore, prompt: string, selection: number[] = []): Promise<Exchange[]> {
  const history: Exchange[] = [];
  const planner = new BuiltInPlanner();
  const { signal } = new AbortController();
  core.begin();
  for (let step = 0; step < 12; step++) {
    const call = await planner.next(prompt, history, signal);
    if (!call) return history;
    const result = core.callTool(call.name, call.args, selection);
    history.push({ ...call, result: result.kind === 'png'
      ? { kind: 'png', base64: Buffer.from(result.bytes).toString('base64') } : result });
  }
  throw new Error('offline plan did not finish within the gateway step limit');
}

describe.skipIf(!existsSync(wasm) && !process.env.CI)('offline planner with real Rust editor core', () => {
  it.each([
    ['Animate a bouncing ball', 'Bounce'],
    ['Make a spinning star', 'Spin'],
    ['Create a pulsing circle', 'Pulse'],
    ['Slide in a card', 'Slide'],
    ['Fade a rectangle', 'Fade'],
  ])('creates and checks %s inside one draft transaction', async (prompt, name) => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      const history = await runDraft(core, prompt);
      expect(history.map((entry) => entry.name)).toEqual([
        'get_document_summary', 'create_shape', 'apply_commands', 'add_keyframes', 'set_interpolation',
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

  it('renders the requested Vietnamese text and undoes the text and its new font together', async () => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      const history = await runDraft(core, 'Create a Vietnamese text banner “Chào buổi sáng”');
      const [node] = core.queryNodes({ typeName: 'Text' });
      const [font] = core.fonts();
      expect(core.text(node!.id).runs).toMatchObject([{ text: 'Chào buổi sáng', fontId: font!.id }]);
      expect(history.slice(-3).map(({ name }) => name)).toEqual(['render_frame', 'validate', 'perf_report']);
      core.commit();
      expect(core.undo()).toBe(true);
      expect(core.queryNodes({ typeName: 'Text' })).toEqual([]);
      expect(core.fonts()).toEqual([]);
    } finally { core.free(); }
  });

  it('draws visible Vietnamese text over existing artwork on a small artboard', async () => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      openSmallArtboard(core);
      core.apply([{ op: 'addShape', parentId: 42, kind: 'rect', rect: [0, 0, 20, 20] }]);
      const before = Buffer.from(core.renderFrame(128, 128));
      await runDraft(core, 'Create a text banner "Chào buổi sáng"');
      expect(Buffer.from(core.renderFrame(128, 128)).equals(before)).toBe(false);
      core.rollback();
      expect(Buffer.from(core.renderFrame(128, 128)).equals(before)).toBe(true);
    } finally { core.free(); }
  });

  it('uses the imported artboard ID for simple motion', async () => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      openSmallArtboard(core);
      await runDraft(core, 'Animate a bouncing ball');
      expect(core.animations().map(({ name }) => name)).toEqual(['Bounce']);
      expect(core.queryNodes({ typeName: 'Shape' })).toMatchObject([{ parentId: 42 }]);
      core.rollback();
    } finally { core.free(); }
  });

  it('makes a button switch to Pressed on pointer down and return to Idle on release', async () => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      await runDraft(core, 'Create a button with a state machine');
      core.commit();
      const [machine] = core.stateMachines();
      const [idle, pressed] = core.animations();
      const states = machine!.layers[0]!.states;
      expect(machine!.name).toBe('Button');
      expect(machine!.listeners.map(({ pointerEvent }) => pointerEvent)).toEqual(['down', 'up', 'exit']);
      core.playStart(machine!.id);
      const state = (animation: number) => states.find(({ animationId }) => animationId === animation)!.id;
      core.playAdvance(0.05);
      expect(core.playCurrentStates()).toEqual([state(idle!.id)]);
      core.drawList();
      expect(core.playPointer(POINTER.down, 120, 120)).toBe(true);
      core.playAdvance(0.05);
      expect(core.playCurrentStates()).toEqual([state(pressed!.id)]);
      expect(core.playPointer(POINTER.up, 120, 120)).toBe(true);
      core.playAdvance(0.05);
      expect(core.playCurrentStates()).toEqual([state(idle!.id)]);
      core.playStop();
      expect(core.undo()).toBe(true);
      expect(core.stateMachines()).toEqual([]);
    } finally { core.free(); }
  });

  it.each([['Animate an IK pendulum swing', 2], ['Make a pendulum loop', 0]])(
    'renders and verifies the rig for %s', async (prompt, chainCount) => {
      const core = await EditorCore.create(readFileSync(wasm));
      try {
        await runDraft(core, prompt);
        const [animation] = core.animations();
        const rig = core.rig({ animation: animation!.id, time: 0.5 });
        expect(rig.bones.map(({ name }) => name)).toEqual(chainCount ? ['Upper arm', 'Lower arm'] : ['Pendulum']);
        if (chainCount) {
          expect(rig.constraints).toMatchObject([{ type: 'ik', chainCount, parentId: rig.bones[1]!.id }]);
          const constraint = rig.constraints[0]!;
          expect(rig.bones[1]!.tip[0]).toBeCloseTo(constraint.targetPos[0], 1);
          expect(rig.bones[1]!.tip[1]).toBeCloseTo(constraint.targetPos[1], 1);
        } else {
          expect(rig.constraints).toEqual([]);
          expect(rig.bones[0]!.rotation).toBeCloseTo(0.6);
        }
        core.rollback();
        expect(core.rig().bones).toEqual([]);
      } finally { core.free(); }
    });

  it('renames only the selected layer and preserves other layers on undo', async () => {
    const core = await EditorCore.create(readFileSync(wasm));
    try {
      const ids = core.apply([
        { op: 'addShape', parentId: 1, kind: 'rect', rect: [0, 0, 50, 50] },
        { op: 'addShape', parentId: 1, kind: 'ellipse', rect: [50, 50, 50, 50] },
      ]);
      await runDraft(core, 'Rename the selected layer to "Loading icon"', [ids[1]!]);
      expect(core.tree()?.children.map(({ name }) => name)).toEqual(['Rectangle 1', 'Loading icon']);
      core.commit();
      expect(core.undo()).toBe(true);
      expect(core.tree()?.children.map(({ name }) => name)).toEqual(['Rectangle 1', 'Ellipse 1']);
    } finally { core.free(); }
  });
});
