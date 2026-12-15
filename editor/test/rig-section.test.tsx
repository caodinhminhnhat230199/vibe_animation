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

    // Unbind removes Skin and VertexWeight children
    fireEvent.click(screen.getByRole('button', { name: 'Unbind' }));
    rerender();
    expect(core.rig().skins).toHaveLength(0);
    expect(screen.queryByRole('button', { name: 'Unbind' })).toBeNull();
  });
});
