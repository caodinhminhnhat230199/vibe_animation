// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EditorCore } from '../src/core/editor-core';
import type { AnimationInfo, Bounds, Command, PropInfo, ShapeInfo } from '../src/core/types';
import { DesignPanel, type DesignCore } from '../src/panels/DesignPanel';
import type { KeyContext } from '../src/panels/keys';

const B0: Bounds = { aabb: [50, 15, 100, 50], obb: { corners: [[50, 15], [150, 15], [150, 65], [50, 65]], width: 100, height: 50, rotation: 0 } };
const info = (value: PropInfo['value'], mixed = false): PropInfo => ({ value, mixed, animated: false });

const linear = { type: 'linear' } as const;
// bounce.vbie.json's animation: the Box (2) keyed on y.
const BOUNCE: AnimationInfo = {
  id: 6, name: 'Bounce', duration: 1, loop: 'pingPong', speed: 1,
  properties: [{ id: 8, objectId: 2, nodeId: 2, objectType: 'Shape', key: 'y', keyframes: [
    { id: 9, time: 0, value: 40, interpolation: linear }, { id: 10, time: 1, value: 160, interpolation: linear }] }],
  events: [],
};
const FILL: ShapeInfo['fills'] = [{ id: 4, index: 1, fillRule: 'nonzero', paint: { id: 5, type: 'SolidColor', color: '#FF3B5BDB' } }];

function setup(
  selection = [2], shapeProps: Record<string, PropInfo> = { opacity: info(1), blendMode: info('normal') },
  keys: KeyContext | null = null, fills: ShapeInfo['fills'] = [],
) {
  const apply = vi.fn((cmds: Command[]) => cmds.map(() => 0));
  const core: DesignCore = {
    bounds: () => B0,
    props: (ids) => (ids[0] === 3 ? { cornerRadius: info(0) } : ids[0] === 5 ? { color: info('#FF3B5BDB') } : shapeProps),
    shape: (): ShapeInfo => ({ box: [0, 0, 100, 50], geometry: [{ id: 3, type: 'Rect' }], fills, strokes: [] }),
    fonts: () => [],
    text: () => { throw new Error('unexpected text query'); },
    rig: () => ({ bones: [], skins: [], constraints: [] }),
    tree: () => null,
    geometryShapes: () => [],
    apply, begin: vi.fn(), commit: vi.fn(), rollback: vi.fn(),
  };
  const finish = vi.fn();
  const edit = (run: () => void) => (finish(), run());
  const { rerender } = render(<DesignPanel core={core} selection={selection} revision={0} edit={edit} keys={keys} />);
  const reselect = (ids: number[]) => rerender(<DesignPanel core={core} selection={ids} revision={1} edit={edit} keys={keys} />);
  const type = (name: string, text: string) => {
    const input = screen.getByRole('textbox', { name });
    fireEvent.change(input, { target: { value: text } });
    fireEvent.keyDown(input, { key: 'Enter' });
  };
  return { apply, core, finish, type, reselect };
}

describe('DesignPanel', () => {
  afterEach(cleanup);

  it('typing_x_applies_a_transform', () => {
    const { apply, finish, type } = setup();
    type('X', '60');
    expect(apply).toHaveBeenCalledWith([{ op: 'transform', ids: [2], matrix: [1, 0, 0, 1, 10, 0] }]);
    expect(finish).toHaveBeenCalledOnce();
  });

  it('typing_w_sets_size', () => {
    const { apply, type } = setup();
    type('W', '120');
    expect(apply).toHaveBeenCalledWith([{ op: 'setSize', ids: [2], width: 120 }]);
  });

  it('opacity_and_radius_and_blend', () => {
    const { apply, type } = setup();
    type('Opacity', '50');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'opacity', value: 0.5 }]);
    type('Corner radius', '8');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 3, key: 'cornerRadius', value: 8 }]);
    fireEvent.change(screen.getByRole('combobox', { name: 'Blend' }), { target: { value: 'multiply' } });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'blendMode', value: 'multiply' }]);
  });

  it('multi_selection_shows_mixed_and_hides_radius', () => {
    const { apply, type } = setup([2, 5], { opacity: info(null, true), blendMode: info(null, true) });
    expect(screen.getByRole<HTMLInputElement>('textbox', { name: 'Opacity' }).placeholder).toBe('Mixed');
    expect(screen.getByRole<HTMLSelectElement>('combobox', { name: 'Blend' }).value).toBe('');
    expect(screen.queryByRole('textbox', { name: 'Corner radius' })).toBeNull();
    type('Opacity', '20');
    expect(apply).toHaveBeenLastCalledWith([
      { op: 'set', id: 2, key: 'opacity', value: 0.2 }, { op: 'set', id: 5, key: 'opacity', value: 0.2 },
    ]);
  });

  it('a_group_has_no_blend_or_radius', () => {
    setup([2], { opacity: info(1) });
    expect(screen.queryByRole('combobox', { name: 'Blend' })).toBeNull();
    expect(screen.queryByRole('textbox', { name: 'Corner radius' })).toBeNull();
  });

  it('scrub_rebuilds_from_the_start_state', () => {
    const { apply, core } = setup();
    const label = screen.getByText('X');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: 5, pointerId: 1, buttons: 1 });
    fireEvent.pointerMove(label, { clientX: 8, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label, { clientX: 8, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'transform', ids: [2], matrix: [1, 0, 0, 1, 8, 0] }]);
    expect(core.begin).toHaveBeenCalledTimes(3);
    expect(core.rollback).toHaveBeenCalledTimes(2);
    expect(core.commit).toHaveBeenCalledOnce();
  });

  it('a_scrub_keeps_its_targets_when_the_selection_changes', () => {
    const { apply, reselect } = setup();
    const label = screen.getByText('Opacity');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: -10, pointerId: 1, buttons: 1 });
    reselect([7]); // e.g. the first preview finished a pen session, which selected its path
    fireEvent.pointerUp(label, { clientX: -10, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'opacity', value: 0.9 }]);
  });

  it('a_mixed_opacity_scrub_moves_each_object_from_its_own_value', () => {
    const { apply, core } = setup([2, 5], { opacity: info(null, true) });
    const own: Record<number, number> = { 2: 0.05, 5: 0.5 };
    core.props = (ids) => (ids.length === 1 ? { opacity: info(own[ids[0]]) } : { opacity: info(null, true) });
    const label = screen.getByText('Opacity');
    fireEvent.pointerDown(label, { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label, { clientX: -10, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label, { clientX: -10, pointerId: 1 });
    expect(apply).toHaveBeenLastCalledWith([
      { op: 'set', id: 2, key: 'opacity', value: 0 }, { op: 'set', id: 5, key: 'opacity', value: 0.4 },
    ]);
  });

  it('blend_select_gives_keys_back_after_a_pick', () => {
    setup();
    const select = screen.getByRole('combobox', { name: 'Blend' });
    select.focus();
    fireEvent.change(select, { target: { value: 'screen' } });
    expect(document.activeElement).not.toBe(select);
  });

  it('paint_section_only_for_one_shape', () => {
    setup();
    expect(screen.getByRole('button', { name: 'Add fill' })).toBeTruthy();
    cleanup();
    setup([2, 5]);
    expect(screen.queryByRole('button', { name: 'Add fill' })).toBeNull();
    cleanup();
    setup([2], { opacity: info(1) }); // a Group
    expect(screen.queryByRole('button', { name: 'Add fill' })).toBeNull();
  });

  it('key_toggles_in_animate_mode', () => {
    const props = { x: info(100), y: info(100), rotation: info(0), opacity: info(1), blendMode: info('normal') };
    const { apply, finish } = setup([2], props, { animation: BOUNCE, time: 0.5 });
    for (const key of ['x', 'y', 'rotation', 'opacity', 'cornerRadius']) {
      expect(screen.getByRole('button', { name: `Keyframe ${key}` })).toBeTruthy();
    }
    expect(screen.getByRole('button', { name: 'Keyframe y' }).className).toContain('key-animated');
    expect(screen.getByRole('button', { name: 'Keyframe x' }).className).toContain('key-none');
    expect(screen.queryByRole('button', { name: /Keyframe (w|h|width|height)$/i })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe x' }));
    expect(finish).toHaveBeenCalledOnce();
    expect(apply).toHaveBeenLastCalledWith([{ op: 'setKeyframe', animationId: 6, id: 2, key: 'x', time: 0.5, value: 100 }]);
  });

  it('a_key_at_the_playhead_toggles_off', () => {
    const { apply } = setup([2], { y: info(40), opacity: info(1) }, { animation: BOUNCE, time: 0 });
    const y = screen.getByRole('button', { name: 'Keyframe y' });
    expect(y.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(y);
    expect(apply).toHaveBeenLastCalledWith([{ op: 'deleteKeyframe', ids: [9] }]);
  });

  it('no_toggles_in_design_mode', () => {
    setup([2], { x: info(100), opacity: info(1), blendMode: info('normal') }, null, FILL);
    expect(screen.queryByRole('button', { name: /^Keyframe/ })).toBeNull();
  });

  it('paint_color_has_a_toggle', () => {
    const { apply } = setup([2], { opacity: info(1), blendMode: info('normal') }, { animation: BOUNCE, time: 0.5 }, FILL);
    fireEvent.click(screen.getByRole('button', { name: 'Keyframe color' }));
    expect(apply).toHaveBeenLastCalledWith([{ op: 'setKeyframe', animationId: 6, id: 5, key: 'color', time: 0.5, value: '#FF3B5BDB' }]);
  });

  it('rotation_of_one_node_sets_its_rotation_by_the_shown_turn', () => {
    const { apply, type } = setup([2], { rotation: info(0.25), opacity: info(1), blendMode: info('normal') });
    const rotation = () => (apply.mock.lastCall?.[0][0] as { value: number }).value;
    type('⟳', '-180'); // Figma sign: -180° is +π
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'rotation', value: expect.any(Number) }]);
    expect(rotation()).toBeCloseTo(0.25 + Math.PI, 9);
    type('⟳', '-360');
    expect(rotation()).toBeCloseTo(0.25 + 2 * Math.PI, 9);
  });

  it('rotation_of_several_nodes_turns_them_as_one', () => {
    const { apply, type } = setup([2, 5]);
    type('⟳', '90');
    expect(apply).toHaveBeenLastCalledWith([{ op: 'transform', ids: [2, 5], matrix: expect.any(Array) }]);
  });

  it('empty_selection_renders_nothing', () => {
    setup([]);
    expect(screen.queryByRole('textbox')).toBeNull();
  });

  it('edits_mask_mode_and_invert_cleanly_without_keyframes', () => {
    // 1) Plain Shape shows Mask=none, hides Invert, has no keyframe toggle on Mask.
    const plain = setup([2], {
      opacity: info(1),
      blendMode: info('normal'),
      maskMode: info('none'),
      invert: info(false),
    });
    const maskSelect = () => screen.getByLabelText('Mask') as HTMLSelectElement;
    expect(Array.from(maskSelect().options).map((o) => o.text)).toEqual(['None', 'Alpha', 'Luminance']);
    expect(maskSelect().value).toBe('none');
    expect(screen.queryByLabelText('Invert')).toBeNull();
    fireEvent.change(maskSelect(), { target: { value: 'alpha' } });
    expect(plain.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'maskMode', value: 'alpha' }]);

    cleanup();
    // 2) Masked Shape shows Invert, commits invert, unsets both on None, and never renders a diamond toggle.
    const masked = setup(
      [2],
      { opacity: info(1), blendMode: info('normal'), maskMode: info('luminance'), invert: info(false) },
      { animation: BOUNCE, time: 0 },
    );
    const invBox = screen.getByLabelText('Invert') as HTMLInputElement;
    expect(invBox.checked).toBe(false);
    expect(maskSelect().closest('.key-row')).toBeNull();
    expect(invBox.closest('.key-row')).toBeNull();
    fireEvent.click(invBox);
    expect(masked.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 2, key: 'invert', value: true }]);
    fireEvent.change(maskSelect(), { target: { value: 'none' } });
    expect(masked.apply).toHaveBeenLastCalledWith([
      { op: 'unset', id: 2, key: 'maskMode' },
      { op: 'unset', id: 2, key: 'invert' },
    ]);

    cleanup();
    // 3) Mixed maskMode/invert shows disabled Mixed and indeterminate checkbox.
    setup([2, 5], {
      opacity: info(1),
      blendMode: info('normal'),
      maskMode: info(null, true),
      invert: info(null, true),
    });
    expect(maskSelect().value).toBe('');
    expect(Array.from(maskSelect().options)[0].text).toBe('Mixed');
    expect((screen.getByLabelText('Invert') as HTMLInputElement).indeterminate).toBe(true);
  });
});

const wasmUrl = join(import.meta.dirname, '../src/wasm/vbie_editor_wasm_bg.wasm');
const built = existsSync(wasmUrl);
const bounceFile = () => new Uint8Array(readFileSync(join(import.meta.dirname, '../../fixtures/bounce.vbie.json')));

/** The DesignPanel on the real core, re-rendered on every revision as App does (also between scrub moves). */
describe.skipIf(!built && !process.env.CI)('DesignPanel on the core', () => {
  let core: EditorCore | undefined;
  afterEach(() => {
    cleanup();
    core?.free();
    core = undefined;
  });

  async function mount() {
    const c = await EditorCore.create(readFileSync(wasmUrl));
    c.open(bounceFile());
    const edit = (run: () => void) => run();
    const ui = () => <DesignPanel core={c} selection={[2]} revision={c.revision} edit={edit} keys={null} />;
    const view = render(ui());
    c.subscribe(() => view.rerender(ui()));
    return c;
  }

  it('an_opacity_scrub_reads_the_start_state_across_rerenders', async () => {
    core = await mount();
    const label = () => screen.getByText('Opacity');
    fireEvent.pointerDown(label(), { clientX: 0, pointerId: 1, button: 0 });
    fireEvent.pointerMove(label(), { clientX: -10, pointerId: 1, buttons: 1 });
    fireEvent.pointerMove(label(), { clientX: -20, pointerId: 1, buttons: 1 });
    fireEvent.pointerUp(label(), { clientX: -20, pointerId: 1 });
    expect(core.props([2]).opacity?.value).toBeCloseTo(0.8, 6);
    expect(core.undo()).toBe(true);
    expect(core.props([2]).opacity?.value).toBe(1);
    expect(core.canUndo).toBe(false); // the scrub was one undo step
  });

  it('rotation_in_animate_keys_a_half_and_a_full_turn', async () => {
    core = await mount();
    const [id] = core.apply([{ op: 'addAnimation', duration: 1 }]);
    core.setPose({ animation: id, time: 1 });
    const keyed = () => {
      const a = core?.animations().find((x) => x.id === id);
      return Object.fromEntries((a?.properties ?? []).map((p) => [p.key, p.keyframes.map((k) => k.value)]));
    };
    const type = (text: string) => {
      const input = screen.getByRole('textbox', { name: '⟳' });
      fireEvent.change(input, { target: { value: text } });
      fireEvent.keyDown(input, { key: 'Enter' });
    };
    type('-180');
    expect(Object.keys(keyed())).toEqual(['rotation']); // no scaleX/scaleY = -1 mirror
    expect(keyed().rotation[0]).toBeCloseTo(Math.PI, 5);
    expect(core.undo()).toBe(true);
    type('-360');
    expect(Object.keys(keyed())).toEqual(['rotation']);
    expect(keyed().rotation[0]).toBeCloseTo(2 * Math.PI, 5);
  });
});
