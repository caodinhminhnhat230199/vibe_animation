// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Command, ShapeInfo, StrokeInfo } from '../src/core/types';
import { EffectsSection } from '../src/panels/EffectsSection';
import { LayerEffect } from '../src/panels/LayerEffect';
import { LiveEdit } from '../src/core/live';
import { newDash, newTrim } from '../src/panels/paint';

const STROKE: StrokeInfo = {
  id: 9, index: 2, thickness: 2, cap: 'butt', join: 'miter', miterLimit: 4,
  paint: { id: 10, type: 'SolidColor', color: '#FF000000' }, trim: null, dash: null,
};
const INFO: ShapeInfo = { box: [-50, -25, 50, 25], geometry: [{ id: 3, type: 'Ellipse' }], fills: [], strokes: [STROKE] };
const EFFECTS: ShapeInfo = {
  ...INFO,
  strokes: [{
    ...STROKE,
    trim: { id: 11, start: 0, end: 0.6, offset: 0.5, mode: 'sequential' },
    dash: { id: 12, offset: 0, segments: [{ id: 13, length: 20 }, { id: 14, length: 10 }] },
  }],
};

function setup(info: ShapeInfo) {
  const core = { apply: vi.fn((cmds: Command[]) => cmds.map(() => 0)), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
  const finish = vi.fn();
  const edit = (run: () => void) => (finish(), run());
  render(<EffectsSection live={new LiveEdit(core)} edit={edit} info={info} />);
  return { core, finish };
}

const type = (name: string, group: string, text: string) => {
  const input = screen.getByRole('group', { name: group }).querySelector<HTMLInputElement>(`input[aria-label="${name}"]`)!;
  fireEvent.change(input, { target: { value: text } });
  fireEvent.keyDown(input, { key: 'Enter' });
};

describe('EffectsSection', () => {
  afterEach(cleanup);

  it('adds_trim_and_dash', () => {
    const { core, finish } = setup(INFO);
    fireEvent.click(screen.getByRole('button', { name: 'Add trim path' }));
    expect(core.apply).toHaveBeenLastCalledWith([newTrim(9)]);
    fireEvent.click(screen.getByRole('button', { name: 'Add dash' }));
    expect(core.apply).toHaveBeenLastCalledWith([newDash(9)]);
    expect(finish).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole('group', { name: 'Trim path' })).toBeNull();
  });

  it('edits_trim_and_dash', () => {
    const { core } = setup(EFFECTS);
    const trim = screen.getByRole('group', { name: 'Trim path' });
    expect(trim.querySelector<HTMLInputElement>('input[aria-label="Offset"]')!.value).toBe('50%');
    type('End', 'Trim path', '30');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 11, key: 'end', value: 0.3 }]);
    fireEvent.change(trim.querySelector('select')!, { target: { value: 'synchronized' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 11, key: 'mode', value: 'synchronized' }]);
    type('Gap', 'Dash', '5');
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 14, key: 'length', value: 5 }]);
    type('Dash', 'Dash', '-4'); // min 0
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 13, key: 'length', value: 0 }]);
    type('Offset', 'Dash', '-3'); // offset may be negative
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 12, key: 'offset', value: -3 }]);
    fireEvent.click(screen.getByRole('button', { name: 'Remove trim path' }));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 11 }]);
    fireEvent.click(screen.getByRole('button', { name: 'Remove dash' }));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 12 }]);
  });

  it('gap_hidden_with_one_segment', () => {
    setup({ ...INFO, strokes: [{ ...STROKE, dash: { id: 12, offset: 0, segments: [{ id: 13, length: 20 }] } }] });
    const dash = screen.getByRole('group', { name: 'Dash' });
    expect(dash.querySelector('input[aria-label="Dash"]')).not.toBeNull();
    expect(dash.querySelector('input[aria-label="Gap"]')).toBeNull();
  });

  it('hidden_without_a_stroke', () => {
    setup({ ...INFO, strokes: [] });
    expect(screen.queryByText('Trim path')).toBeNull();
  });
});

describe('LayerEffect', () => {
  afterEach(cleanup);

  it('dispatches effectMode, effectRadius, and effectColor commands', () => {
    const core = { apply: vi.fn((cmds: Command[]) => cmds.map(() => 0)), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const edit = (run: () => void) => run();
    const live = new LiveEdit(core);
    const view = render(<LayerEffect
      props={{
        effectMode: { value: 'none', mixed: false, animated: false },
        effectRadius: { value: 4, mixed: false, animated: false },
        effectColor: { value: '#FF00DFFF', mixed: false, animated: false },
      }}
      ids={[7]}
      live={live}
      edit={edit}
      keying={null}
    />);

    fireEvent.change(screen.getByLabelText('Layer effect'), { target: { value: 'blur' } });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 7, key: 'effectMode', value: 'blur' }]);

    view.rerender(<LayerEffect
      props={{
        effectMode: { value: 'glow', mixed: false, animated: false },
        effectRadius: { value: 6, mixed: false, animated: false },
        effectColor: { value: '#FF00DFFF', mixed: false, animated: false },
      }}
      ids={[7]}
      live={live}
      edit={edit}
      keying={null}
    />);

    const radius = screen.getByLabelText('Effect radius') as HTMLInputElement;
    fireEvent.change(radius, { target: { value: '12' } });
    fireEvent.keyDown(radius, { key: 'Enter' });
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 7, key: 'effectRadius', value: 12 }]);

    fireEvent.change(screen.getByLabelText('Layer effect'), { target: { value: 'none' } });
    expect(core.apply).toHaveBeenLastCalledWith([
      { op: 'unset', id: 7, key: 'effectMode' },
      { op: 'unset', id: 7, key: 'effectRadius' },
      { op: 'unset', id: 7, key: 'effectColor' },
    ]);
  });

  it('adds, toggles, reorders, and removes v1.6 multi-effect stack entries', () => {
    const core = { apply: vi.fn((cmds: Command[]) => cmds.map(() => 0)), begin: vi.fn(), commit: vi.fn(), rollback: vi.fn() };
    const edit = (run: () => void) => run();
    const live = new LiveEdit(core);
    render(
      <LayerEffect
        props={{ effectMode: { value: 'none', mixed: false, animated: false } }}
        ids={[7]}
        live={live}
        edit={edit}
        keying={null}
        stack={[
          { id: 20, type: 'DropShadow', index: 2, enabled: true, blurRadius: 8, offsetX: 0, offsetY: 4, spread: 0, effectTint: '#80000000' },
          { id: 21, type: 'OuterGlow', index: 3, enabled: true, blurRadius: 12, spread: 0, effectTint: '#FF00DFFF' },
        ]}
      />,
    );

    fireEvent.change(screen.getByLabelText('Add effect'), { target: { value: 'BackgroundBlur' } });
    expect(core.apply).toHaveBeenLastCalledWith([{
      op: 'create',
      object: { type: 'BackgroundBlur', parentId: 7, props: { blurRadius: 10, enabled: true } },
    }]);

    fireEvent.click(screen.getByLabelText('Toggle Drop shadow'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'set', id: 20, key: 'enabled', value: false }]);

    fireEvent.click(screen.getByLabelText('Move Outer glow up'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'move', id: 21, parentId: 7, index: 2 }]);

    fireEvent.click(screen.getByLabelText('Remove Drop shadow'));
    expect(core.apply).toHaveBeenLastCalledWith([{ op: 'delete', id: 20 }]);
  });

  it('toggles Animate keyframes and supports live rollback/undo on multi-effect properties', () => {
    const core = {
      apply: vi.fn((cmds: Command[]) => cmds.map((_, idx) => 500 + idx)),
      begin: vi.fn(),
      commit: vi.fn(),
      rollback: vi.fn(),
      props: vi.fn(() => ({
        blurRadius: { value: 8, mixed: false, animated: false },
        spread: { value: 2, mixed: false, animated: false },
        offsetX: { value: 3, mixed: false, animated: false },
        offsetY: { value: 4, mixed: false, animated: false },
        effectTint: { value: '#FF00DFFF', mixed: false, animated: false },
      })),
    };
    const edit = (run: () => void) => run();
    const live = new LiveEdit(core);
    render(
      <LayerEffect
        props={{ effectMode: { value: 'none', mixed: false, animated: false } }}
        ids={[7]}
        live={live}
        edit={edit}
        keying={{
          keys: {
            animation: {
              id: 100,
              name: 'Idle',
              duration: 1,
              loop: 'loop',
              speed: 1,
              properties: [],
              events: [],
            },
            time: 0.5,
          },
          core,
          edit,
        }}
        stack={[
          {
            id: 20,
            type: 'DropShadow',
            index: 2,
            enabled: true,
            blurRadius: 8,
            offsetX: 3,
            offsetY: 4,
            spread: 2,
            effectTint: '#FF00DFFF',
          },
        ]}
      />,
    );

    const expectedValues: Record<string, number | string> = {
      blurRadius: 8,
      spread: 2,
      offsetX: 3,
      offsetY: 4,
      effectTint: '#FF00DFFF',
    };
    for (const label of ['blurRadius', 'spread', 'offsetX', 'offsetY', 'effectTint']) {
      fireEvent.click(screen.getByLabelText(`Keyframe ${label}`));
      expect(core.apply).toHaveBeenLastCalledWith([
        {
          op: 'setKeyframe',
          animationId: 100,
          id: 20,
          key: label,
          time: 0.5,
          value: expectedValues[label],
        },
      ]);
    }

    // Live edit preview begins a transaction, and live.cancel() rolls it back cleanly.
    live.change(() => [{ op: 'set', id: 20, key: 'spread', value: 12 }], 'preview');
    expect(core.begin).toHaveBeenCalledTimes(1);
    live.cancel();
    expect(core.rollback).toHaveBeenCalledTimes(1);
    expect(live.open).toBe(false);

    // Label scrub cancellation also triggers live rollback cleanly via Escape.
    const blurLabel = screen.getAllByText('Blur').find((el) => el.tagName === 'SPAN')!;
    const target = blurLabel as unknown as { setPointerCapture?: (id: number) => void; releasePointerCapture?: (id: number) => void };
    target.setPointerCapture ??= () => {};
    target.releasePointerCapture ??= () => {};
    fireEvent.pointerDown(blurLabel, { pointerId: 1, button: 0, buttons: 1, clientX: 10 });
    fireEvent.pointerMove(blurLabel, { pointerId: 1, buttons: 1, clientX: 15 });
    expect(core.begin).toHaveBeenCalledTimes(2);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(core.rollback).toHaveBeenCalledTimes(2);
    expect(live.open).toBe(false);
  });
});
