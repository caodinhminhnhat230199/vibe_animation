// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import type { ConstraintInfo } from '../src/core/types';
import { DesignPanel } from '../src/panels/DesignPanel';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';
import { drawConstraints } from '../src/viewport/overlay';

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl) && existsSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm.js'));

describe.skipIf(!built && !process.env.CI)('ConstraintsSection inside DesignPanel', () => {
  let core: EditorCore;

  beforeEach(async () => {
    core = await EditorCore.create(readFileSync(wasmUrl));
  });

  afterEach(() => {
    cleanup();
    core.free();
  });

  it('the_number_of_queries_does_not_grow_with_the_layer_count', () => {
    const queries = (count: number) => {
      const board = core.artboard()!.id;
      const [first] = core.apply(Array.from({ length: count }, (_, i) => ({
        op: 'addShape' as const, parentId: board, kind: 'rect' as const, rect: [i * 10, 0, 8, 8] as [number, number, number, number],
      })));
      const edit = makeEdit(createStore<UiState>(initialUi), () => {}, () => core.animations());
      const panel = () => <DesignPanel core={core} selection={[first]} revision={core.revision} edit={edit} keys={null} />;
      const view = render(panel());
      core.apply([{ op: 'set', id: first, key: 'x', value: count }]);
      const parse = vi.spyOn(JSON, 'parse'); // every core query decodes one JSON result
      view.rerender(panel());
      const calls = parse.mock.calls.length;
      parse.mockRestore();
      view.unmount();
      return calls;
    };
    const small = queries(2);
    expect(small).toBeGreaterThan(0);
    expect(queries(60)).toBe(small);
  });

  it('adds_edits_keys_and_deletes_ik_constraint_on_bone', () => {
    const board = core.artboard()!.id;
    const [b1] = core.apply([{ op: 'addBone', parentId: board, name: 'Upper', x: 50, y: 50, boneLength: 60 }]);
    const [b2] = core.apply([{ op: 'addBone', parentId: b1, name: 'Lower', x: 60, y: 0, boneLength: 50 }]);
    const [target] = core.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Target', x: 120, y: 90 } } }]);
    const [emptyGroup] = core.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Helper' } } }]);
    const [pathShape] = core.apply([{ op: 'addShape', parentId: board, kind: 'rect', rect: [10, 10, 80, 40] }]);
    core.apply([{ op: 'set', id: pathShape, key: 'name', value: 'Track' }]);
    const ui = createStore<UiState>({ ...initialUi, selection: [b2] });
    const edit = makeEdit(ui, () => {}, () => core.animations());

    const view = render(<DesignPanel core={core} selection={[b2]} revision={core.revision} edit={edit} keys={null} />);
    const rerender = (sel = [b2], keys: { animation: ReturnType<EditorCore['animations']>[0]; time: number } | null = null) =>
      view.rerender(<DesignPanel core={core} selection={sel} revision={core.revision} edit={edit} keys={keys} />);

    // Add IK constraint on b2; targets exclude b2 and b1 (chainCount = 2). Check select blur.
    const addSel = screen.getByRole('combobox', { name: 'Add constraint' }) as HTMLSelectElement;
    expect([...addSel.options].some((o) => o.value === 'ik')).toBe(true);
    const addBlur = vi.spyOn(addSel, 'blur');
    fireEvent.change(addSel, { target: { value: 'ik' } });
    expect(addBlur).toHaveBeenCalledOnce();
    rerender();

    expect(core.rig().constraints).toHaveLength(1);
    const ik = core.rig().constraints[0];
    expect(ik.type).toBe('ik');
    if (ik.type !== 'ik') throw new Error('expected ik');

    const targetSel = screen.getByRole('combobox', { name: 'IK target' }) as HTMLSelectElement;
    const targetBlur = vi.spyOn(targetSel, 'blur');
    const optValues = [...targetSel.options].map((o) => Number(o.value));
    expect(optValues).not.toContain(b1);
    expect(optValues).not.toContain(b2);
    expect(optValues).toContain(target);
    expect(optValues).toContain(emptyGroup);
    expect(optValues).toContain(pathShape);

    // Switch target to emptyGroup, edit chainCount=1, toggle Invert, edit strength, key strength.
    fireEvent.change(targetSel, { target: { value: String(emptyGroup) } });
    expect(targetBlur).toHaveBeenCalledOnce();
    rerender();
    expect(core.rig().constraints[0].targetId).toBe(emptyGroup);

    const chainField = screen.getByRole('textbox', { name: 'IK chain count' });
    fireEvent.change(chainField, { target: { value: '1' } });
    fireEvent.keyDown(chainField, { key: 'Enter' });
    rerender();
    expect((core.rig().constraints[0] as Extract<ConstraintInfo, { type: 'ik' }>).chainCount).toBe(1);

    fireEvent.click(screen.getByLabelText('Invert'));
    rerender();
    expect((core.rig().constraints[0] as Extract<ConstraintInfo, { type: 'ik' }>).invertDirection).toBe(true);

    const strField = screen.getByRole('textbox', { name: 'IK strength' });
    fireEvent.change(strField, { target: { value: '0.5' } });
    fireEvent.keyDown(strField, { key: 'Enter' });
    rerender();
    expect(core.rig().constraints[0].strength).toBeCloseTo(0.5, 4);

    // Keyframe strength in Animate mode.
    ui.set({ mode: 'animate' });
    const [animId] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    core.setPose({ animation: animId, time: 0.5 });
    const anim = () => core.animations()[0];
    rerender([b2], { animation: anim(), time: 0.5 });
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe strength' }));
    expect(anim().properties.some((p) => p.objectId === ik.id && p.key === 'strength')).toBe(true);

    // Delete constraint.
    fireEvent.click(screen.getByRole('button', { name: 'Delete IK constraint' }));
    rerender();
    expect(core.rig().constraints).toHaveLength(0);
  });

  it('edits_spatial_and_follow_path_constraints_on_non_bone_nodes', () => {
    const board = core.artboard()!.id;
    const [box] = core.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Follower' } } }]);
    const [target] = core.apply([{ op: 'create', object: { type: 'Group', parentId: board, props: { name: 'Goal' } } }]);
    const [track] = core.apply([{ op: 'addShape', parentId: board, kind: 'rect', rect: [0, 0, 100, 100] }]);
    core.apply([{ op: 'set', id: track, key: 'name', value: 'Track' }]);
    const ui = createStore<UiState>({ ...initialUi, selection: [box] });
    const edit = makeEdit(ui, () => {}, () => core.animations());
    const view = render(<DesignPanel core={core} selection={[box]} revision={core.revision} edit={edit} keys={null} />);
    const rerender = () => view.rerender(<DesignPanel core={core} selection={[box]} revision={core.revision} edit={edit} keys={null} />);

    // Non-bone node hides IK option.
    const addSel = screen.getByRole('combobox', { name: 'Add constraint' }) as HTMLSelectElement;
    expect([...addSel.options].some((o) => o.value === 'ik')).toBe(false);

    // Add Rotation, Scale, Transform, Distance, FollowPath.
    for (const k of ['rotation', 'scale', 'transform', 'distance', 'followPath']) {
      fireEvent.change(screen.getByRole('combobox', { name: 'Add constraint' }), { target: { value: k } });
      rerender();
    }
    expect(core.rig().constraints).toHaveLength(5);

    // Rotation converts degrees to radians in core.
    const rotField = screen.getByRole('textbox', { name: 'Rotation offset' });
    fireEvent.change(rotField, { target: { value: '90' } });
    fireEvent.keyDown(rotField, { key: 'Enter' });
    rerender();
    const rot = core.rig().constraints.find((c) => c.type === 'rotation') as Extract<ConstraintInfo, { type: 'rotation' }>;
    expect(rot.offsetAngle).toBeCloseTo(Math.PI / 2, 4);

    // Distance updates value and mode.
    const distField = screen.getByRole('textbox', { name: 'Distance' });
    fireEvent.change(distField, { target: { value: '75' } });
    fireEvent.keyDown(distField, { key: 'Enter' });
    rerender();
    const modeSel = screen.getByRole('combobox', { name: 'Distance mode' }) as HTMLSelectElement;
    const modeBlur = vi.spyOn(modeSel, 'blur');
    fireEvent.change(modeSel, { target: { value: 'min' } });
    expect(modeBlur).toHaveBeenCalledOnce();
    rerender();
    const dist = core.rig().constraints.find((c) => c.type === 'distance') as Extract<ConstraintInfo, { type: 'distance' }>;
    expect(dist.distance).toBe(75);
    expect(dist.distanceMode).toBe('min');

    // FollowPath targets only geometry-bearing Shapes (`Track`, not `Goal`), edits offset & angle in deg.
    const fpTargetSel = screen.getByRole('combobox', { name: 'Follow path target' }) as HTMLSelectElement;
    expect([...fpTargetSel.options].map((o) => Number(o.value))).toEqual([track]);
    expect([...fpTargetSel.options].map((o) => Number(o.value))).not.toContain(target);
    const offsetField = screen.getByRole('textbox', { name: 'Path offset' });
    fireEvent.change(offsetField, { target: { value: '0.25' } });
    fireEvent.keyDown(offsetField, { key: 'Enter' });
    rerender();
    const fpAngleField = screen.getByRole('textbox', { name: 'Follow path angle' });
    fireEvent.change(fpAngleField, { target: { value: '45' } });
    fireEvent.keyDown(fpAngleField, { key: 'Enter' });
    rerender();
    const fp = core.rig().constraints.find((c) => c.type === 'followPath') as Extract<ConstraintInfo, { type: 'followPath' }>;
    expect(fp.pathOffset).toBeCloseTo(0.25, 4);
    expect(fp.offsetAngle).toBeCloseTo(Math.PI / 4, 4);

    // Animate mode keyframes distance, pathOffset, and offsetAngle cleanly.
    ui.set({ mode: 'animate' });
    const [animId] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    core.setPose({ animation: animId, time: 0.5 });
    const anim = () => core.animations()[0];
    view.rerender(<DesignPanel core={core} selection={[box]} revision={core.revision} edit={edit} keys={{ animation: anim(), time: 0.5 }} />);
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe distance' }));
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe path offset' }));
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe offset angle' }));
    expect(anim().properties.some((p) => p.objectId === dist.id && p.key === 'distance')).toBe(true);
    expect(anim().properties.some((p) => p.objectId === fp.id && p.key === 'pathOffset')).toBe(true);
    expect(anim().properties.some((p) => p.objectId === rot.id && p.key === 'offsetAngle')).toBe(true);

    // Transform & Scale checkboxes work.
    const orientBox = screen.getByLabelText('Orient');
    fireEvent.click(orientBox);
    rerender();
    expect((core.rig().constraints.find((c) => c.type === 'followPath') as Extract<ConstraintInfo, { type: 'followPath' }>).orient).toBe(false);

    const rotCheck = screen.getByLabelText('Rot');
    fireEvent.click(rotCheck);
    rerender();
    expect((core.rig().constraints.find((c) => c.type === 'transform') as Extract<ConstraintInfo, { type: 'transform' }>).copyRotation).toBe(false);
  });
});

describe('drawConstraints overlay', () => {
  it('draws_dashed_link_and_target_marker_only_when_selected', () => {
    const ctx = {
      save: vi.fn(),
      restore: vi.fn(),
      setLineDash: vi.fn(),
      beginPath: vi.fn(),
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      arc: vi.fn(),
      stroke: vi.fn(),
      lineWidth: 0,
      strokeStyle: '',
    } as unknown as CanvasRenderingContext2D;
    const constraints: ConstraintInfo[] = [{
      id: 99,
      parentId: 10,
      type: 'ik',
      targetId: 20,
      strength: 1,
      parentPos: [30, 40],
      targetPos: [90, 120],
      chainCount: 2,
      invertDirection: false,
    }];
    const camera = { x: 0, y: 0, zoom: 1 };

    drawConstraints(ctx, constraints, [999], camera);
    expect(ctx.stroke).not.toHaveBeenCalled();

    drawConstraints(ctx, constraints, [10], camera);
    expect(ctx.save).toHaveBeenCalledOnce();
    expect(ctx.setLineDash).toHaveBeenCalledWith([4, 4]);
    expect(ctx.setLineDash).toHaveBeenCalledWith([]);
    expect(ctx.arc).toHaveBeenCalledWith(90, 120, 4, 0, 2 * Math.PI);
    expect(ctx.stroke).toHaveBeenCalledTimes(2);
    expect(ctx.restore).toHaveBeenCalledOnce();

    // Also draws when only `targetId` is selected.
    vi.clearAllMocks();
    drawConstraints(ctx, constraints, [20], camera);
    expect(ctx.stroke).toHaveBeenCalledTimes(2);
  });
});
