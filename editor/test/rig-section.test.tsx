// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeEdit } from '../src/app/edit';
import { EditorCore } from '../src/core/editor-core';
import { DesignPanel } from '../src/panels/DesignPanel';
import { createStore } from '../src/store/store';
import { initialUi, type UiState } from '../src/store/ui';

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl) && existsSync(join(import.meta.dirname, '../src/wasm/vbie_editor_wasm.js'));

describe.skipIf(!built && !process.env.CI)('RigSection inside DesignPanel', () => {
  let core: EditorCore;

  beforeEach(async () => {
    core = await EditorCore.create(readFileSync(wasmUrl));
  });

  afterEach(() => {
    cleanup();
    core.free();
  });

  it('edits_and_keys_bone_length_and_skips_shape_query', () => {
    const board = core.artboard()!.id;
    const [boneId] = core.apply([{ op: 'addBone', parentId: board, x: 50, y: 100, boneLength: 60 }]);
    const ui = createStore<UiState>({ ...initialUi, selection: [boneId] });
    const edit = makeEdit(ui, () => {}, () => core.animations());
    const shapeSpy = vi.spyOn(core, 'shape');

    const view = render(
      <DesignPanel core={core} selection={[boneId]} revision={core.revision} edit={edit} keys={null} />,
    );
    expect(shapeSpy).not.toHaveBeenCalled();

    const lenField = screen.getByRole('textbox', { name: 'Length' });
    fireEvent.change(lenField, { target: { value: '95' } });
    fireEvent.keyDown(lenField, { key: 'Enter' });
    expect(core.rig().bones[0].boneLength).toBe(95);

    // Animate mode diamond toggles boneLength keyframe cleanly
    ui.set({ mode: 'animate' });
    const [animId] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    core.setPose({ animation: animId, time: 0.5 });
    const anim = () => core.animations()[0];
    view.rerender(
      <DesignPanel core={core} selection={[boneId]} revision={core.revision} edit={edit} keys={{ animation: anim(), time: 0.5 }} />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe Bone length' }));
    expect(anim().properties.some((p) => p.objectId === boneId && p.key === 'boneLength')).toBe(true);
  });

  it('binds_edits_vertex_weights_and_unbinds_points_path_skin', () => {
    const board = core.artboard()!.id;
    const [b1] = core.apply([{ op: 'addBone', parentId: board, x: 50, y: 100, boneLength: 50 }]);
    const [b2] = core.apply([{ op: 'addBone', parentId: b1, x: 50, y: 0, boneLength: 50 }]);
    const [shapeId] = core.apply([
      {
        op: 'addPath',
        parentId: board,
        closed: false,
        vertices: [{ x: 50, y: 100 }, { x: 150, y: 100 }],
      },
    ]);
    const ui = createStore<UiState>({ ...initialUi, selection: [shapeId] });
    const edit = makeEdit(ui, () => {}, () => core.animations());

    const view = render(
      <DesignPanel core={core} selection={[shapeId]} revision={core.revision} edit={edit} keys={null} />,
    );
    const rerender = () =>
      view.rerender(<DesignPanel core={core} selection={[shapeId]} revision={core.revision} edit={edit} keys={null} />);

    // Unbound path shows Bind button + bone checkboxes
    fireEvent.click(screen.getByRole('button', { name: 'Bind' }));
    rerender();
    expect(core.rig().skins).toHaveLength(1);
    expect(core.rig().skins[0].boneIds).toEqual([b1, b2]);

    // Edit Vertex 1's weight on Bone 2
    const wInput = screen.getByRole('textbox', { name: 'Vertex 1 Bone 2' });
    fireEvent.change(wInput, { target: { value: '0.25' } });
    fireEvent.keyDown(wInput, { key: 'Enter' });
    rerender();
    expect(core.rig().skins[0].vertices[0].weights).toEqual([
      { boneId: b1, weight: 1 },
      { boneId: b2, weight: 0.25 },
    ]);

    // Setting weight to 0 deletes that VertexWeight entry
    fireEvent.change(screen.getByRole('textbox', { name: 'Vertex 1 Bone 2' }), { target: { value: '0' } });
    fireEvent.keyDown(screen.getByRole('textbox', { name: 'Vertex 1 Bone 2' }), { key: 'Enter' });
    rerender();
    expect(core.rig().skins[0].vertices[0].weights).toEqual([{ boneId: b1, weight: 1 }]);

    // Toggle bone checkbox (uncheck b2) -> Rebind binds only b1
    fireEvent.click(screen.getByRole('checkbox', { name: 'Bone 2' }));
    fireEvent.click(screen.getByRole('button', { name: 'Rebind' }));
    rerender();
    expect(core.rig().skins[0].boneIds).toEqual([b1]);

    // Unbind is one bounded core delete, removing Skin and all of its vertex weights.
    const beforeUnbind = core.exportBinary();
    const skinId = core.rig().skins[0].id;
    const applySpy = vi.spyOn(core, 'apply');
    fireEvent.click(screen.getByRole('button', { name: 'Unbind' }));
    expect(applySpy).toHaveBeenCalledWith([{ op: 'delete', id: skinId }]);
    rerender();
    expect(core.rig().skins).toHaveLength(0);
    expect(screen.queryByRole('button', { name: 'Unbind' })).toBeNull();
    expect(core.undo()).toBe(true);
    expect(core.exportBinary()).toEqual(beforeUnbind);
  });

  it('selects_each_points_path_in_a_shape_for_binding', () => {
    const board = core.artboard()!.id;
    core.apply([{ op: 'addBone', parentId: board, x: 0, y: 0 }]);
    const [shapeId] = core.apply([{ op: 'addPath', parentId: board, vertices: [{ x: 0, y: 0 }, { x: 10, y: 0 }] }]);
    core.apply([{ op: 'create', object: { type: 'PointsPath', parentId: shapeId, children: [
      { type: 'Vertex', props: { x: 0, y: 10 } }, { type: 'Vertex', props: { x: 10, y: 10 } },
    ] } }]);
    const paths = core.shape(shapeId).geometry.filter((g) => g.type === 'PointsPath');
    expect(paths).toHaveLength(2);
    const ui = createStore<UiState>({ ...initialUi, selection: [shapeId] });
    const edit = makeEdit(ui, () => {}, () => core.animations());
    const view = render(<DesignPanel core={core} selection={[shapeId]} revision={core.revision} edit={edit} />);
    fireEvent.change(screen.getByRole('combobox', { name: 'Skin path' }), { target: { value: String(paths[1].id) } });
    fireEvent.click(screen.getByRole('button', { name: 'Bind' }));
    view.rerender(<DesignPanel core={core} selection={[shapeId]} revision={core.revision} edit={edit} />);
    expect(core.rig().skins.map((s) => s.pathId)).toEqual([paths[1].id]);
    fireEvent.change(screen.getByRole('combobox', { name: 'Skin path' }), { target: { value: String(paths[0].id) } });
    fireEvent.click(screen.getByRole('button', { name: 'Bind' }));
    expect(core.rig().skins.map((s) => s.pathId)).toEqual([paths[1].id, paths[0].id]);
  });

  it('disables_an_unassigned_fifth_weight_when_four_are_active', () => {
    const board = core.artboard()!.id;
    const bones = Array.from({ length: 5 }, (_, n) =>
      core.apply([{ op: 'addBone', parentId: board, x: n * 20, y: 0 }])[0]);
    const [shapeId] = core.apply([{ op: 'addPath', parentId: board, vertices: [{ x: 0, y: 0 }, { x: 10, y: 0 }] }]);
    const pathId = core.shape(shapeId).geometry.find((g) => g.type === 'PointsPath')!.id;
    core.apply([{ op: 'bindSkin', pathId, boneIds: bones }]);
    const vertexId = core.rig().skins[0].vertices[0].id;
    core.apply([{ op: 'setVertexWeights', vertexId, weights: bones.slice(0, 4).map((boneId) => ({ boneId, weight: 0.25 })) }]);
    const ui = createStore<UiState>({ ...initialUi, selection: [shapeId] });
    const edit = makeEdit(ui, () => {}, () => core.animations());
    render(<DesignPanel core={core} selection={[shapeId]} revision={core.revision} edit={edit} />);
    expect((screen.getByRole('textbox', { name: 'Vertex 1 Bone 5' }) as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole('textbox', { name: 'Vertex 1 Bone 4' }) as HTMLInputElement).disabled).toBe(false);
  });
});
