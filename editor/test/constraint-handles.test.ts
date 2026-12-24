import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import type { ConstraintInfo, ConstraintKind, Pt2 } from '../src/core/types';
import { createStore, type Store } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { dragConstraint, pickConstraint, type ConstraintGizmo } from '../src/tools/constraint-handles';
import { SelectTool } from '../src/tools/select';

let core: EditorCore;
let ui: Store<UiState>;
let tool: SelectTool;
beforeEach(async () => {
  core = await EditorCore.create(readFileSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm')));
  ui = createStore(initialUi);
  tool = new SelectTool(core, ui);
});
afterEach(() => core.free());

const p = ([x, y]: Pt2) => ({ x, y, shift: false, alt: false, mod: false, down: true });
const rect = (x: number, y: number) => core.apply([{ op: 'addShape', parentId: core.tree()!.id, kind: 'rect', rect: [x - 10, y - 10, 20, 20] }])[0]!;
const constrain = (parentId: number, targetId: number, kind: ConstraintKind) => {
  core.apply([{ op: 'addConstraint', parentId, targetId, kind }]);
  ui.set({ selection: [parentId] });
};
const drag = (from: Pt2, ...to: Pt2[]) => {
  tool.down(p(from));
  for (const at of to) tool.move(p(at));
  tool.up();
};
const only = <T extends ConstraintInfo['type']>(type: T) => core.rig().constraints.find((c) => c.type === type) as Extract<ConstraintInfo, { type: T }>;

describe('constraint handles', () => {
  it('sets the distance from the far side of the ring, as one undo step', () => {
    const [node, target] = [rect(100, 100), rect(200, 100)];
    constrain(node, target, { type: 'distance', distance: 50, distanceMode: 'limit' });
    const before = core.saveJson({ version: 1, selection: [], view: initialUi.camera });
    drag([250, 100], [270, 100], [280, 100]);
    expect(only('distance').distance).toBe(80);
    expect(only('distance').parentPos[0]).toBeCloseTo(120, 3);
    core.undo();
    expect(core.saveJson({ version: 1, selection: [], view: initialUi.camera })).toBe(before);
  });

  it('turns the offset angle by the angle the handle moves', () => {
    const [node, target] = [rect(100, 100), rect(300, 300)];
    constrain(node, target, { type: 'rotation', offsetAngle: 0 });
    drag([100, 44], [156, 100]);
    expect(only('rotation').offsetAngle).toBeCloseTo(Math.PI / 2, 2);
  });

  it('slides along the path to the point nearest the pointer', () => {
    const line = core.apply([{ op: 'addPath', parentId: core.tree()!.id, closed: false, vertices: [{ x: 100, y: 200 }, { x: 300, y: 200 }] }])[0]!;
    const node = rect(50, 50);
    constrain(node, line, { type: 'followPath', pathOffset: 0.25, orient: false, offsetAngle: 0 });
    drag([150, 200], [250, 230]);
    expect(only('followPath').pathOffset).toBeCloseTo(0.75, 3);
    expect(only('followPath').parentPos[0]).toBeCloseTo(250, 1);
  });

  it('counts whole turns round a closed path instead of jumping back', () => {
    const points: Pt2[] = [[0, 0], [100, 0], [100, 100], [0, 100], [0, 0]];
    const gizmo: ConstraintGizmo = { id: 1, key: 'pathOffset', value: 0.9, points };
    const held = pickConstraint([gizmo], [0, 40], 1)!;
    expect(dragConstraint(held, [0, 10])).toBeCloseTo(0.975, 3);
    expect(dragConstraint(held, [40, 0])).toBeCloseTo(1.1, 3);
  });

  it('hides with the constraints in the View menu', () => {
    const [node, target] = [rect(100, 100), rect(200, 100)];
    constrain(node, target, { type: 'distance', distance: 50, distanceMode: 'limit' });
    ui.set({ viewOptions: { ...initialUi.viewOptions!, showConstraints: false } });
    drag([250, 100], [280, 100]);
    expect(only('distance').distance).toBe(50);
  });
});
