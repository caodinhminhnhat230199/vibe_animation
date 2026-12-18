import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { boneParentInv, buildDirectGizmos, directDragCommands, pickDirectHandle } from '../src/tools/direct-handles';
import { applyWeightBrush } from '../src/tools/weight_brush';
import { EditorCore } from '../src/core/editor-core';
import { drawConstraints } from '../src/viewport/overlay';

const wasmBytes = readFileSync(new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url));

describe('rig pro tools (bone tip drag, pole target, weight brush)', () => {
  it('supports bone tip drag commands updating boneLength and rotation atomically', async () => {
    const core = await EditorCore.create(wasmBytes);
    try {
      const [b0] = core.apply([{ op: 'addBone', parentId: 1, x: 100, y: 100, boneLength: 40 }]);
      const rig = core.rig();
      const bone = rig.bones.find((b) => b.id === b0)!;
      const parentInv = boneParentInv(bone.world, {
        x: 100, y: 100, originX: 0, originY: 0, rotation: 0, scaleX: 1, scaleY: 1,
      })!;
      const gizmos = buildDirectGizmos({
        id: b0,
        world: parentInv,
        shape: null,
        cornerRadius: null,
        nodeProps: null,
        boneTip: { boneId: b0, start: bone.start, tip: bone.tip, parentInv },
      });
      const drag = pickDirectHandle(gizmos, bone.tip, 1, false);
      expect(drag?.kind).toBe('boneTip');
      const cmds = directDragCommands(drag!, [100, 160]); // 60px straight down (+pi/2)
      expect(cmds).toEqual([
        { op: 'set', id: b0, key: 'boneLength', value: expect.closeTo(60, 3) },
        { op: 'set', id: b0, key: 'rotation', value: expect.closeTo(Math.PI / 2, 3) },
      ]);
    } finally {
      core.free();
    }
  });

  it('paints normalized weights via applyWeightBrush in add, subtract, and smooth modes', () => {
    const verts = [
      { id: 10, pos: [100, 100] as [number, number], weights: [{ boneId: 2, weight: 1 }] },
      { id: 11, pos: [200, 200] as [number, number], weights: [{ boneId: 2, weight: 1 }] },
    ];
    const addCmds = applyWeightBrush(verts, { center: [100, 100], radius: 30, boneId: 3, strength: 0.5, mode: 'add' });
    expect(addCmds).toHaveLength(1);
    expect(addCmds[0]).toMatchObject({ op: 'setVertexWeights', vertexId: 10 });
    const weights = (addCmds[0] as { weights: { boneId: number; weight: number }[] }).weights;
    expect(weights.reduce((s, w) => s + w.weight, 0)).toBeCloseTo(1, 5);
    expect(weights.find((w) => w.boneId === 3)?.weight).toBeCloseTo(0.5, 5);

    const subCmds = applyWeightBrush(
      [{ id: 10, pos: [100, 100], weights }],
      { center: [100, 100], radius: 30, boneId: 3, strength: 1, mode: 'subtract' },
    );
    expect((subCmds[0] as { weights: { boneId: number; weight: number }[] }).weights[0].boneId).toBe(2);

    const smoothCmds = applyWeightBrush(
      [{ id: 10, pos: [100, 100], weights: [{ boneId: 2, weight: 0.8 }, { boneId: 3, weight: 0.2 }] }],
      { center: [100, 100], radius: 30, boneId: 3, strength: 1, mode: 'smooth' },
    );
    const sw = (smoothCmds[0] as { weights: { boneId: number; weight: number }[] }).weights;
    expect(sw[0].weight).toBeCloseTo(0.5, 5);
    expect(sw[1].weight).toBeCloseTo(0.5, 5);
  });

  it('draws IK pole-target and distance-radius constraint gizmos cleanly', () => {
    const ops: string[] = [];
    const ctx = {
      save: () => ops.push('save'),
      restore: () => ops.push('restore'),
      setLineDash: () => {},
      beginPath: () => {},
      moveTo: () => {},
      lineTo: () => {},
      closePath: () => {},
      arc: () => ops.push('arc'),
      stroke: () => ops.push('stroke'),
      lineWidth: 1,
      strokeStyle: '',
    } as unknown as CanvasRenderingContext2D;
    drawConstraints(
      ctx,
      [
        {
          id: 9,
          parentId: 2,
          type: 'ik',
          targetId: 4,
          strength: 1,
          parentPos: [100, 100],
          targetPos: [150, 100],
          chainCount: 2,
          invertDirection: false,
          poleTargetId: 5,
          polePos: [125, 40],
        },
        {
          id: 10,
          parentId: 6,
          type: 'distance',
          targetId: 4,
          strength: 1,
          parentPos: [100, 120],
          targetPos: [150, 100],
          distance: 45,
          distanceMode: 'limit',
        },
      ],
      [4],
      { x: 0, y: 0, zoom: 1 },
    );
    // 2 target circles + 1 distance radius circle = 3 arcs
    expect(ops.filter((o) => o === 'arc')).toHaveLength(3);
  });
});
