import { existsSync, readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { commandSchema, EditorCore } from '../src/core/editor-core';
import { LiveEdit } from '../src/core/live';
import { EditorError, POINTER } from '../src/core/types';

const fixtures = new URL('../../fixtures/', import.meta.url);
const wasmUrl = new URL('../src/wasm/vbie_editor_wasm_bg.wasm', import.meta.url);
const built = existsSync(wasmUrl) && existsSync(new URL('../src/wasm/vbie_editor_wasm.js', import.meta.url));
const bounce = () => new Uint8Array(readFileSync(new URL('bounce.vbie.json', fixtures)));
const button = () => new Uint8Array(readFileSync(new URL('button.vbie.json', fixtures)));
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

  it('tracks document edits separately via docRevision without bumping on setPose', () => {
    core.open(bounce());
    const docRev = core.docRevision;
    const rev = core.revision;
    const [anim] = core.animations();
    core.setPose({ animation: anim.id, time: 0.25 });
    expect(core.revision).toBe(rev + 1);
    expect(core.docRevision).toBe(docRev);
    core.apply([{ op: 'set', id: 2, key: 'x', value: 120 }]);
    expect(core.docRevision).toBe(docRev + 1);
  });

  it('reuses the layer tree on transform edits and refreshes its name and visibility', () => {
    core.open(bounce());
    const before = core.tree();
    core.apply([{ op: 'set', id: 2, key: 'x', value: 110 }]);
    expect(core.tree()).toBe(before);
    core.apply([
      { op: 'set', id: 2, key: 'name', value: 'Moved' },
      { op: 'set', id: 2, key: 'x', value: 120 },
    ]);
    const renamed = core.tree();
    expect(renamed?.children[0]?.name).toBe('Moved');
    expect(renamed).not.toBe(before);
    core.apply([{ op: 'set', id: 2, key: 'opacity', value: 0 }]);
    expect(core.tree()?.children[0]?.hidden).toBe(true);
    expect(core.undo()).toBe(true);
    expect(core.tree()?.children[0]?.hidden).toBeUndefined();
  });

  it('a_drag_reuses_the_structural_queries_and_a_structural_change_refreshes_them', () => {
    core.open(button());
    const read = () => [core.tree(), core.animations(), core.stateMachines(), core.artboards(), core.events(), core.geometryShapes()];
    const id = core.tree()!.children[0]!.id;
    const before = read();
    const live = new LiveEdit(core);
    for (const x of [10, 20, 30]) live.drag([{ op: 'transform', ids: [id], matrix: [1, 0, 0, 1, x, 0] }]);
    live.commit();
    read().forEach((value, i) => expect(value).toBe(before[i]));

    const [animation] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    expect(core.animations().at(-1)!.id).toBe(animation);
    const [shape] = core.apply([{ op: 'addShape', parentId: core.artboard()!.id, kind: 'rect', rect: [0, 0, 10, 10] }]);
    expect(core.geometryShapes()).toContain(shape);
    core.undo();
    expect(core.geometryShapes()).not.toContain(shape);
    core.open(bounce());
    expect(core.geometryShapes()).toEqual([2]);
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
    expect(Buffer.from(core.drawList())).toEqual(readFileSync(new URL('golden/bounce/t0000.bin', fixtures)));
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

  it('compound_commands_and_new_queries_through_the_bridge', () => {
    expect(core.apply([{ op: 'addShape', parentId: 1, kind: 'rect', rect: [10, 20, 100, 50] }])).toEqual([2]);
    expect(core.shape(2).geometry).toEqual([{ id: 3, type: 'Rect' }]);
    expect(core.shape(2).fills.map((f) => f.index)).toEqual([1]);
    expect(core.path(2).paths).toEqual([]);
    expect(core.snapTargets([2])).toEqual([[0, 0, 400, 400]]);
    expect(core.copy([2]).objects[0].type).toBe('Shape');
    let err: unknown;
    try {
      core.shape(1);
    } catch (e) {
      err = e;
    }
    expect(err).toBeInstanceOf(EditorError);
    expect((err as EditorError).code).toBe('notShape');
  });

  it('clip_source_tags_copies_and_binds_pastes', () => {
    core.open(new TextEncoder().encode(JSON.stringify({
      format: 'vbie', version: { major: 1, minor: 0 }, objects: [
        { type: 'Artboard', id: 1, name: 'A', width: 100, height: 100 },
        { type: 'Shape', id: 2, parentId: 1 },
        { type: 'Rect', id: 3, parentId: 2, width: 10, height: 10 },
        { type: 'Group', id: 4, parentId: 1 },
        { type: 'ClipPath', id: 5, parentId: 4, sourceId: 2 },
      ],
    })));
    core.setClipSource('doc-a');
    const clip = core.copy([4]);
    expect(clip.source).toBe('doc-a');
    const [group] = core.apply([{ op: 'paste', parentId: 1, objects: clip.objects, source: clip.source }]);
    expect(core.props([group + 1]).sourceId.value).toBe(2); // the outside reference binds
    core.setClipSource('doc-b');
    const [other] = core.apply([{ op: 'paste', parentId: 1, objects: clip.objects, source: clip.source }]);
    expect(core.tree()!.children.map((c) => c.id)).toEqual([2, 4, group, other]);
    expect(core.apply([{ op: 'group', ids: [2, 4] }, { op: 'duplicate', ids: [other] }, { op: 'ungroup', ids: [other] }])).toHaveLength(2);
    expect(core.apply([{ op: 'setSize', ids: [2], width: 20 }, { op: 'place', ids: [2], parentId: 1 }])).toEqual([]);
    expect(core.apply([{ op: 'addPath', parentId: 1, vertices: [{ x: 0, y: 0 }, { x: 5, y: 5, outX: 1 }], closed: true }])).toHaveLength(1);
  });

  it('import_svg_notifies_and_reports', () => {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect x="10" y="10" width="20" height="10" fill="#ff0000"/></svg>';
    let n = 0;
    core.subscribe(() => n++);
    expect(core.importSvg(svg, 'Test', [5, 6])).toEqual({ id: 2, report: { width: 100, height: 50, paths: 1, skipped: {} } });
    expect(n).toBe(1);
    expect(core.props([2]).x.value).toBe(5);
    expect(core.undo()).toBe(true);
    expect(() => core.importSvg('<svg', 'Bad')).toThrow(EditorError);
  });

  it('pose_drives_draws_queries_and_keying', () => {
    core.open(bounce());
    let n = 0;
    core.subscribe(() => n++);
    const rev = core.revision;
    core.setPose({ animation: 6, time: 0.5 });
    expect([core.revision, n]).toEqual([rev + 1, 1]);
    core.setPose({ animation: 6, time: 0.5 });
    expect([core.revision, n]).toEqual([rev + 1, 1]);
    core.bounds([2])!.aabb.forEach((v, i) => expect(v).toBeCloseTo([75, 50, 50, 100][i], 3));
    expect(core.props([2]).y.value).toBeCloseTo(100, 3);
    expect(core.drawList().length).toBeGreaterThan(0);
    core.apply([{ op: 'set', id: 2, key: 'x', value: 150 }]);
    expect(core.animations()[0].properties.find((p) => p.key === 'x')!.keyframes)
      .toEqual([{ id: 15, time: 0.5, value: 150, interpolation: { type: 'linear' } }]);
    core.setPose(null);
    expect(core.props([2]).x.value).toBe(100);
  });

  it('pose_is_dropped_when_its_animation_goes', () => {
    core.open(bounce());
    const [anim] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    core.setPose({ animation: anim, time: 0.5 });
    let n = 0;
    core.subscribe(() => n++);
    expect(core.undo()).toBe(true);
    expect([core.pose, n]).toEqual([null, 1]);
    expect(core.drawList().length).toBeGreaterThan(0);
    expect(core.props([2]).x.value).toBe(100);
    core.setPose({ animation: 6, time: 0.5 });
    core.open(bounce());
    expect(core.pose).toBeNull();
  });

  it('pose_contract', () => {
    core.open(bounce());
    const wasm = (core as unknown as { wasm: { query: (q: string) => string } }).wasm;
    const sent = vi.spyOn(wasm, 'query');
    core.props([2]);
    expect(sent.mock.calls[0][0]).not.toContain('animation');
    const base = core.copy([2]);
    core.setPose({ animation: 6, time: 0.5 });
    expect(core.copy([2])).toEqual(base);
    const rev = core.revision;
    expect(core.apply([])).toEqual([]);
    expect([core.revision, core.canUndo]).toEqual([rev, false]);
    core.apply([{ op: 'set', id: 2, key: 'x', value: 150 }, { op: 'set', id: 2, key: 'opacity', value: 0.5 }]);
    expect(core.animations()[0].properties).toHaveLength(4);
    expect(core.undo()).toBe(true);
    expect([core.canUndo, core.animations()[0].properties.length]).toEqual([false, 2]);
    expect(() => core.setPose({ animation: 6, time: NaN })).toThrow(RangeError);
  });

  it('ai_bridge', () => {
    core.open(bounce());
    expect([...core.renderFrame(200, 200, { animation: 6, time: 0.5 }).slice(0, 4)]).toEqual([0x89, 0x50, 0x4e, 0x47]);
    expect((core.summary() as { animations: { name: string }[] }).animations[0].name).toBe('Bounce');
    const schema = commandSchema();
    expect(typeof schema).toBe('object');
    expect(JSON.stringify(schema)).toContain('"setKeyframe"');
  });

  it('failed_init_is_not_cached', async () => {
    vi.resetModules(); // a fresh bridge and wasm-bindgen module, nothing initialised yet
    const { EditorCore: Fresh } = await import('../src/core/editor-core');
    await expect(Fresh.create(new Uint8Array([0, 1, 2, 3]))).rejects.toThrow();
    const fresh = await Fresh.create(readFileSync(wasmUrl));
    expect(fresh.tree()?.type).toBe('Artboard');
    fresh.free();
  });

  it('state_machine_bridge', () => {
    core.open(button());
    expect(core.stateMachines()[0].layers[0].transitions.length).toBe(8);
    expect(core.events().map((e) => e.name)).toEqual(['press', 'success']);
    expect(core.animations()[3].events).toEqual([{ id: 56, eventId: 15, time: 0.4 }]);
    expect(core.apply([{ op: 'addInput', stateMachineId: 58, kind: 'number' }])).toEqual([94]);
  });

  it('play_bridge', () => {
    core.open(button());
    let n = 0;
    core.subscribe(() => n++);
    core.playStart(58);
    expect([n, core.playing]).toEqual([1, true]);
    expect(core.playCurrentStates()).toEqual([65]);
    expect(core.drawList().length).toBeGreaterThan(0);
    expect(core.playPointer(POINTER.move, 100, 100)).toBe(true);
    expect(core.playAdvance(0.1)).toBe(true);
    expect(n).toBe(2);
    expect(core.playInputs()[0]).toEqual({ name: 'hover', type: 'bool', value: true });
    expect(core.playFireTrigger('success')).toBe(true);
    core.playAdvance(0.2);
    core.playAdvance(0.25);
    expect(core.playEvents()).toEqual([{ name: 'success', payload: 'done' }]);

    core.apply([{ op: 'set', id: 2, key: 'name', value: 'B' }]);
    expect(core.playing).toBe(false);
    let err: unknown;
    try {
      core.playAdvance(0.1);
    } catch (e) {
      err = e;
    }
    expect(err).toBeInstanceOf(EditorError);
    expect((err as EditorError).code).toBe('notPlaying');
    expect(core.playing).toBe(false);
  });

  it('text_bridge_adds_font_and_text_and_draws', () => {
    const roboto = readFileSync(new URL('../../fixtures/fonts/Roboto-Regular.ttf', import.meta.url));
    const [fontId] = core.apply([{ op: 'addFont', name: 'Roboto', bytes: roboto.toString('base64') }]);
    expect(core.fonts()).toEqual([{ id: fontId, name: 'Roboto', byteLength: roboto.byteLength }]);
    const [textId] = core.apply([
      { op: 'addText', parentId: 1, rect: [20, 30, 180, 50], text: 'Hello vbie', fontId },
    ]);
    const info = core.text(textId);
    expect(info.width).toBe(180);
    expect(info.height).toBe(50);
    expect(info.runs[0].text).toBe('Hello vbie');
    expect(core.bounds([textId])?.aabb).toEqual([20, 30, 180, 50]);
    expect(core.drawList().length).toBeGreaterThan(0);
  });

  it('rig_bridge_adds_bones_binds_skin_and_queries_posed_rig', () => {
    const [b1] = core.apply([{ op: 'addBone', parentId: 1, x: 50, y: 100, boneLength: 60 }]);
    const [b2] = core.apply([{ op: 'addBone', parentId: b1, x: 60, y: 0, boneLength: 40 }]);
    const [shapeId] = core.apply([
      { op: 'addPath', parentId: 1, closed: false, vertices: [{ x: 50, y: 100 }, { x: 150, y: 100 }] },
    ]);
    const path = core.path(shapeId).paths[0];
    const [skinId] = core.apply([{ op: 'bindSkin', pathId: path.id, boneIds: [b1, b2] }]);

    const baseRig = core.rig();
    expect(baseRig.bones).toHaveLength(2);
    expect(baseRig.bones[0].start).toEqual([50, 100]);
    expect(baseRig.bones[1].tip).toEqual([150, 100]);
    expect(baseRig.skins[0].id).toBe(skinId);
    expect(baseRig.skins[0].vertices[0].weights).toEqual([{ boneId: b1, weight: 1 }]);

    core.apply([
      {
        op: 'setVertexWeights',
        vertexId: path.vertices[0].id,
        weights: [{ boneId: b1, weight: 0.4 }, { boneId: b2, weight: 0.6 }],
      },
    ]);
    const weights = core.rig().skins[0].vertices[0].weights;
    expect(weights.map((w) => w.boneId)).toEqual([b1, b2]);
    expect(weights[0].weight).toBeCloseTo(0.4, 5);
    expect(weights[1].weight).toBeCloseTo(0.6, 5);

    // Opening rig-skin.vbie.json exposes animated bones at posed time.
    core.open(new Uint8Array(readFileSync(new URL('rig-skin.vbie.json', fixtures))));
    const posed = core.rig({ animation: 80, time: 1.0 });
    expect(posed.bones.length).toBe(4);
    expect(posed.skins).toHaveLength(1);
    expect(posed.bones[2].rotation).toBeCloseTo(-0.95, 5);
    expect(posed.constraints).toEqual([]);
    expect(JSON.stringify(commandSchema())).toContain('"bindSkin"');
    expect(JSON.stringify(commandSchema())).toContain('"addConstraint"');
  });

  it('rig_bridge_adds_and_queries_constraints', () => {
    const [b1] = core.apply([{ op: 'addBone', parentId: 1, x: 50, y: 100, boneLength: 50 }]);
    const [b2] = core.apply([{ op: 'addBone', parentId: b1, x: 50, y: 0, boneLength: 50 }]);
    const [target] = core.apply([{ op: 'addShape', parentId: 1, kind: 'rect', rect: [80, 120, 20, 20] }]);
    const [ik] = core.apply([
      { op: 'addConstraint', parentId: b2, targetId: target, kind: { type: 'ik', chainCount: 2 } },
    ]);

    const rig = core.rig();
    expect(rig.constraints).toHaveLength(1);
    expect(rig.constraints[0]).toMatchObject({
      id: ik,
      parentId: b2,
      type: 'ik',
      targetId: target,
      chainCount: 2,
      invertDirection: false,
      strength: 1,
    });
    expect(rig.bones[1].tip[0]).toBeCloseTo(90, 0);
    expect(rig.bones[1].tip[1]).toBeCloseTo(130, 0);

    core.open(new Uint8Array(readFileSync(new URL('rig-ik.vbie.json', fixtures))));
    const ikRig = core.rig({ animation: 200, time: 0.5 });
    expect(ikRig.constraints.length).toBeGreaterThanOrEqual(6);
  });
});
