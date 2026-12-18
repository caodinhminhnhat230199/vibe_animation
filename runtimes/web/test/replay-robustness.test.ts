import { describe, expect, it, vi } from 'vitest';
import type { Command } from '../src/render/decode';
import { browserHost } from '../src/render/host';
import { Replayer } from '../src/render/replay';
import { drawn, fakeHost, fill, names, recorder, run, solid, stroke } from './fakes';

const path = (verbs: number[], points: number[]): Command => ({
  op: 'definePath',
  id: 1,
  verbs: Uint8Array.from(verbs),
  points: Float32Array.from(points),
});
const define = (...bytes: number[]): Command => ({ op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.from(bytes) });
const bitmap = () => ({ close: vi.fn() }) as unknown as ImageBitmap;

describe('Replayer paths like tiny-skia PathBuilder', () => {
  it('closed_lone_move_is_kept_and_stroked', () => {
    // `M 10 10 Z`: two verbs kept, so a round cap draws a dot in the reference.
    expect(drawn(run([path([0, 3], [10, 10]), stroke(6)]).calls)).toEqual(['stroke']);
  });

  it('consecutive_moves_keep_the_last', () => {
    expect(drawn(run([path([0, 0, 1], [NaN, NaN, 0, 0, 1, 0]), fill(solid)]).calls)).toEqual(['fill']);
    // A leading or repeated CLOSE is dropped: `Z M Z Z` keeps two verbs.
    expect(drawn(run([path([3, 0, 3, 3], [1, 1]), stroke(6)]).calls)).toEqual(['stroke']);
    // A lone MOVE (after merging) is empty.
    expect(drawn(run([path([0, 0], [1, 1, 2, 2]), stroke(6)]).calls)).toEqual([]);
  });
});

describe('Replayer robustness', () => {
  it('a_throwing_context_still_pops_every_entry', () => {
    let layer = recorder();
    const host = { ...fakeHost().host, createLayer: (w: number, h: number) => (layer = recorder(w, h, 'fill')).ctx };
    const r = recorder();
    const cmds: Command[] = [path([0, 1, 1], [0, 0, 1, 0, 1, 1]), { op: 'save' }, { op: 'layerBegin', opacity: 1, blend: 0 }, fill(solid)];
    expect(() => new Replayer(host).replay(r.ctx, cmds)).toThrow('fill failed');
    expect(names(layer.calls).at(-1)).toBe('restore');
    expect(names(r.calls).slice(-3)).toEqual(['drawImage', 'restore', 'restore']);
  });

  it('zero_size_target_layer_acts_as_save', () => {
    const { host, layers } = fakeHost();
    const r = recorder(0, 50);
    new Replayer(host).replay(r.ctx, [{ op: 'layerBegin', opacity: 0.5, blend: 0 }, { op: 'layerEnd' }]);
    expect(layers).toHaveLength(0);
    expect(names(r.calls)).toEqual(['save', 'restore']);
  });

  it('synchronous_host_throw_is_a_failed_decode', async () => {
    const decoded = vi.fn();
    const replayer = new Replayer(
      {
        ...fakeHost().host,
        decodeImage: () => {
          throw new Error('no decoder');
        },
      },
      decoded,
    );
    expect(() => replayer.replay(recorder().ctx, [define(1)])).not.toThrow();
    await replayer.imagesReady();
    expect(decoded).not.toHaveBeenCalled();
  });

  it('throwing_callback_does_not_reject_images_ready', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const replayer = new Replayer(fakeHost().host, () => {
      throw new Error('render failed');
    });
    replayer.replay(recorder().ctx, [define(1)]);
    await expect(replayer.imagesReady()).resolves.toBeUndefined();
    expect(error).toHaveBeenCalledTimes(1);
    error.mockRestore();
  });

  it('bitmaps_are_closed_on_replace_clear_and_stale_decode', async () => {
    const bitmaps = [bitmap(), bitmap(), bitmap()];
    let n = 0;
    const replayer = new Replayer(fakeHost(async () => bitmaps[n++]).host);
    replayer.replay(recorder().ctx, [define(1)]);
    await replayer.imagesReady();
    replayer.replay(recorder().ctx, [define(2)]);
    expect((bitmaps[0] as ImageBitmap).close).toHaveBeenCalledTimes(1);
    await replayer.imagesReady();
    replayer.clear();
    expect((bitmaps[1] as ImageBitmap).close).toHaveBeenCalledTimes(1);
    // Replaced while decoding: the late bitmap is closed, never stored.
    replayer.replay(recorder().ctx, [define(3)]);
    replayer.clear();
    await replayer.imagesReady();
    expect((bitmaps[2] as ImageBitmap).close).toHaveBeenCalledTimes(1);
  });
});

describe('browserHost', () => {
  it('decodes_without_colour_space_conversion', async () => {
    const create = vi.fn(async () => ({}) as ImageBitmap);
    vi.stubGlobal('createImageBitmap', create);
    await browserHost.decodeImage(Uint8Array.of(1, 2), 'jpeg');
    const [blob, options] = create.mock.calls[0] as unknown as [Blob, ImageBitmapOptions];
    expect(blob.type).toBe('image/jpeg');
    expect(blob.size).toBe(2);
    expect(options).toEqual({ colorSpaceConversion: 'none' });
    vi.unstubAllGlobals();
  });
});

describe('Mask robustness', () => {
  it('caps_mask_layers_at_max_depth_and_handles_zero_size', () => {
    const { host, layers } = fakeHost();
    const r = recorder();
    const cmds: Command[] = [];
    for (let i = 0; i < 18; i++) cmds.push({ op: 'maskBegin', mode: 0 });
    for (let i = 0; i < 18; i++) cmds.push({ op: 'maskContent' });
    for (let i = 0; i < 18; i++) cmds.push({ op: 'maskEnd' });
    new Replayer(host).replay(r.ctx, cmds);
    // MAX_LAYER_DEPTH = 32 -> 16 active masks * 2 layers = 32; 17th/18th do not allocate layers.
    expect(layers).toHaveLength(32);

    const zHost = fakeHost();
    const zCtx = recorder(0, 0);
    new Replayer(zHost.host).replay(zCtx.ctx, [{ op: 'maskBegin', mode: 0 }, { op: 'maskContent' }, { op: 'maskEnd' }]);
    expect(zHost.layers).toHaveLength(0);
    expect(names(zCtx.calls)).toEqual(['save', 'restore', 'save', 'restore']);
  });

  it('unwinds_malformed_mask_streams_and_does_not_collapse_across_masks', () => {
    const { host, layers } = fakeHost();
    const r = recorder();
    const cmds: Command[] = [
      path([0, 1, 1, 1, 3], [0, 0, 10, 0, 10, 10, 0, 10]),
      { op: 'maskContent' },
      { op: 'maskEnd' },
      // Incomplete mask without maskContent discards without drawing onto parent.
      { op: 'maskBegin', mode: 0 },
      { op: 'save' },
      fill(solid),
      { op: 'maskEnd' },
      // LAYER_BEGIN + mask must NOT collapse lookahead.
      { op: 'layerBegin', opacity: 0.5, blend: 0 },
      { op: 'maskBegin', mode: 0 },
      { op: 'save' },
      fill(solid),
      { op: 'maskContent' },
      { op: 'save' },
      fill(solid),
      { op: 'maskEnd' },
      { op: 'layerEnd' },
    ];
    new Replayer(host).replay(r.ctx, cmds);
    // Incomplete mask allocated 2 layers (indices 0,1) but never drew onto r.ctx; outer layer allocated layer[0] + inner mask [1,2] -> max 3 pooled layers, and only outer layerEnd drew onto r.ctx.
    expect(layers).toHaveLength(3);
    expect(drawn(r.calls)).toEqual(['drawImage']);
  });

  it('shrinks_idle_layers_and_keeps_saves_balanced_when_drawImage_throws', () => {
    const { host, layers } = fakeHost();
    const replayer = new Replayer(host);
    const cmds3: Command[] = [
      { op: 'definePath', id: 1, verbs: Uint8Array.from([0, 1, 1, 3]), points: Float32Array.from([0, 0, 10, 0, 10, 10]) },
      { op: 'layerBegin', opacity: 0.5, blend: 0 },
      { op: 'layerBegin', opacity: 0.5, blend: 0 },
      fill(solid),
      fill(solid),
      { op: 'layerEnd' },
      fill(solid),
      fill(solid),
      { op: 'layerEnd' },
    ];
    replayer.replay(recorder().ctx, cmds3);
    expect(replayer.pooledLayerCount).toBe(2);
    expect(layers[1].ctx.canvas.width).toBe(100);

    // 60 frames with 0 offscreen layers shrinks pool down to 0 and zeros released canvases.
    for (let i = 0; i < 60; i++) replayer.replay(recorder().ctx, []);
    expect(replayer.pooledLayerCount).toBe(0);
    expect(layers[1].ctx.canvas.width).toBe(0);

    // Throwing `drawImage` inside layerEnd still calls matching `restore()` on target.
    const failTarget = recorder(100, 100, 'drawImage');
    expect(() => replayer.replay(failTarget.ctx, cmds3)).toThrow('drawImage failed');
    const saves = failTarget.calls.filter((c) => c[0] === 'save').length;
    const restores = failTarget.calls.filter((c) => c[0] === 'restore').length;
    expect(saves).toBe(restores);
    expect(saves).toBeGreaterThan(0);
  });
});
