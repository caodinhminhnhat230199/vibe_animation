import { readFileSync } from 'node:fs';
import { createCanvas, Path2D as CanvasPath2D } from '@napi-rs/canvas';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { decode, type Command, type MaskMode, type Paint } from '../src/render/decode';
import { Replayer, type Ctx2D, type ReplayHost } from '../src/render/replay';
import { drawn, fakeHost, FakeGradient, FakePath2D, fill, names, recorder, rect, run, solid, stroke } from './fakes';

const golden = new URL('../../../fixtures/golden/', import.meta.url);

describe('Replayer', () => {
  it('replays_bounce_t0500', () => {
    const { calls } = run(decode(new Uint8Array(readFileSync(new URL('bounce/t0500.bin', golden)))));
    expect(names(calls)).toEqual(['save', 'transform', 'save', 'transform', 'set fillStyle', 'fill', 'restore', 'restore']);
    expect(calls[4]).toEqual(['set', 'fillStyle', 'rgba(59,91,219,1)']);
  });

  it('fill_linear_builds_the_gradient', () => {
    const contract = decode(new Uint8Array(readFileSync(new URL('contract/drawlist.bin', golden))));
    const linear = contract.find((c) => c.op === 'fill' && c.paint.kind === 'linear')!;
    const { calls } = run([rect, { ...linear, pathId: 1 } as Command]);
    expect(calls[0]).toEqual(['createLinearGradient', 0, 0, 10, 0]);
    const g = calls[1][2] as FakeGradient;
    expect(calls[1].slice(0, 2)).toEqual(['set', 'fillStyle']);
    expect(g.stops).toEqual([
      [0, 'rgba(255,0,0,1)'],
      [1, 'rgba(0,0,255,0.5019607843137255)'],
    ]);
    expect(calls[2][0]).toBe('fill');
    expect(calls[2][2]).toBe('nonzero');
  });

  it('stroke_sets_every_style_field', () => {
    const contract = decode(new Uint8Array(readFileSync(new URL('contract/drawlist.bin', golden))));
    const s = contract.filter((c) => c.op === 'stroke')[1];
    const { calls } = run([rect, s]);
    expect(calls).toContainEqual(['set', 'lineWidth', 1.5]);
    expect(calls).toContainEqual(['set', 'lineCap', 'round']);
    expect(calls).toContainEqual(['set', 'lineJoin', 'round']);
    expect(calls).toContainEqual(['set', 'miterLimit', 4]);
    expect(names(calls).at(-1)).toBe('stroke');
  });

  it('replays_the_whole_contract', () => {
    const contract = decode(new Uint8Array(readFileSync(new URL('contract/drawlist.bin', golden))));
    const { host, layers } = fakeHost();
    const { calls } = run(contract, host);
    // Outer LAYER_BEGIN (depth 0) + inner MASK_BEGIN (maskCtx + contentCtx at depths 1, 2) = 3 pooled layers.
    expect(layers).toHaveLength(3);
    expect(names(calls).at(-1)).toBe('restore');
  });

  it('clip_applies_matrix_then_restores_transform', () => {
    const { calls } = run([rect, { op: 'clipPath', pathId: 1, rule: 1, m: [1, 0, 0, 1, 0.5, -0.5] }]);
    expect(calls[0]).toEqual(['getTransform']);
    expect(calls[1]).toEqual(['transform', 1, 0, 0, 1, 0.5, -0.5]);
    expect(calls[2][0]).toBe('clip');
    expect(calls[2][2]).toBe('evenodd');
    expect(calls[3]).toEqual(['setTransform', 2, 0, 0, 2, 3, 4]);
  });

  it('layer_composites_into_parent', () => {
    const { host, layers } = fakeHost();
    const replayer = new Replayer(host);
    // Two draws: an offscreen layer (one draw collapses, see below).
    const frame = [rect, { op: 'layerBegin', opacity: 0.5, blend: 1 }, fill(solid), fill(solid), { op: 'layerEnd' }] as Command[];
    const parent = recorder();
    replayer.replay(parent.ctx, frame);
    expect(layers).toHaveLength(1);
    const layer = layers[0];
    expect(layer.canvas).toEqual({ width: 100, height: 50 });
    expect(names(layer.calls)).toEqual(['setTransform', 'clearRect', 'save', 'setTransform', 'set fillStyle', 'fill', 'set fillStyle', 'fill', 'restore']);
    expect(layer.calls[3]).toEqual(['setTransform', { a: 2, b: 0, c: 0, d: 2, e: 3, f: 4 }]);
    expect(parent.calls).toEqual([
      ['getTransform'],
      ['save'],
      ['setTransform', 1, 0, 0, 1, 0, 0],
      ['set', 'globalAlpha', 0.5],
      ['set', 'globalCompositeOperation', 'multiply'],
      ['drawImage', layer.canvas, 0, 0],
      ['restore'],
    ]);
    replayer.replay(recorder().ctx, frame);
    expect(layers).toHaveLength(1);
    // A new target size recreates the pooled layer.
    replayer.replay(recorder(200, 50).ctx, frame);
    expect(layers).toHaveLength(2);
  });

  it('single_draw_layer_collapses_into_alpha_and_blend', () => {
    const layer = (opacity: number, ...body: Command[]): Command[] => [{ op: 'layerBegin', opacity, blend: 1 }, ...body, { op: 'layerEnd' }];
    for (const draw of [fill(solid), stroke(2)]) {
      const { host, layers } = fakeHost();
      const { calls } = run([rect, ...layer(0.5, draw)], host);
      expect(layers, draw.op).toHaveLength(0);
      expect(calls.slice(0, 3), draw.op).toEqual([['save'], ['set', 'globalAlpha', 0.5], ['set', 'globalCompositeOperation', 'multiply']]);
      expect(names(calls).slice(-2), draw.op).toEqual([draw.op, 'restore']);
    }
    // IMAGE: its opacity times the layer's.
    const { host, layers } = fakeHost();
    const replayer = new Replayer(host);
    replayer.replay(recorder().ctx, [{ op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) }]);
    return replayer.imagesReady().then(() => {
      const r = recorder();
      replayer.replay(r.ctx, layer(0.5, { op: 'image', id: 1, x: 0, y: 0, width: 1, height: 1, opacity: 0.5 }));
      expect(layers).toHaveLength(0);
      expect(r.calls).toContainEqual(['set', 'globalAlpha', 0.25]);
      expect(names(r.calls).slice(-3)).toEqual(['drawImage', 'restore', 'restore']);
    });
  });

  it('layers_that_do_not_hold_exactly_one_draw_stay_offscreen', () => {
    const begin: Command = { op: 'layerBegin', opacity: 0.5, blend: 1 };
    const end: Command = { op: 'layerEnd' };
    for (const body of [
      [fill(solid), fill(solid)],
      [{ op: 'save' }, fill(solid), { op: 'restore' }],
      [{ op: 'transform', m: [1, 0, 0, 1, 1, 1] }, fill(solid)],
      [{ op: 'clipPath', pathId: 1, rule: 0, m: [1, 0, 0, 1, 0, 0] }, fill(solid)],
      [begin, fill(solid), end],
      [],
    ] as Command[][]) {
      const { host, layers } = fakeHost();
      run([rect, begin, ...body, end], host);
      expect(layers.length, JSON.stringify(body.map((c) => c.op))).toBeGreaterThan(0);
    }
    // One draw not followed by LAYER_END (list ends): offscreen too.
    const { host, layers } = fakeHost();
    run([rect, begin, fill(solid)], host);
    expect(layers).toHaveLength(1);
  });

  it('unbalanced_restore_does_not_pop_host_state', () => {
    expect(names(run([{ op: 'restore' }, { op: 'layerEnd' }]).calls)).toEqual([]);
  });

  it('open_entries_are_closed_at_end', () => {
    const { host, layers } = fakeHost();
    const { calls } = run([{ op: 'save' }, { op: 'layerBegin', opacity: 1, blend: 0 }], host);
    expect(names(layers[0].calls).at(-1)).toBe('restore');
    expect(names(calls)).toEqual(['save', 'getTransform', 'save', 'setTransform', 'set globalAlpha', 'set globalCompositeOperation', 'drawImage', 'restore', 'restore']);
  });

  it('layers_deeper_than_32_act_as_save', () => {
    const { host, layers } = fakeHost();
    const open = Array.from({ length: 33 }, (): Command => ({ op: 'layerBegin', opacity: 0, blend: 1 }));
    run([...open, { op: 'layerEnd' }], host);
    expect(layers).toHaveLength(32);
    // The 33rd is a SAVE on the 32nd layer, and its LAYER_END a RESTORE.
    expect(names(layers[31].calls)).toEqual(['setTransform', 'clearRect', 'save', 'setTransform', 'save', 'restore', 'restore']);
  });

  it('image_skipped_until_decoded_then_drawn', async () => {
    let resolve!: (img: CanvasImageSource) => void;
    const { host } = fakeHost(() => new Promise((r) => (resolve = r)));
    const decoded = vi.fn();
    const replayer = new Replayer(host, decoded);
    const frame: Command[] = [
      { op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1, 2) },
      { op: 'image', id: 1, x: -5, y: -5, width: 10, height: 10, opacity: 0.75 },
    ];
    const first = recorder();
    replayer.replay(first.ctx, frame);
    expect(drawn(first.calls)).toEqual([]);
    expect(host.decodeImage).toHaveBeenCalledWith(Uint8Array.of(1, 2), 'png');
    const img = {} as CanvasImageSource;
    resolve(img);
    await replayer.imagesReady();
    expect(decoded).toHaveBeenCalledTimes(1);
    const second = recorder();
    replayer.replay(second.ctx, frame);
    expect(second.calls).toEqual([
      ['save'],
      ['set', 'globalAlpha', 0.75],
      ['set', 'imageSmoothingEnabled', true],
      ['set', 'imageSmoothingQuality', 'low'],
      ['drawImage', img, -5, -5, 10, 10],
      ['restore'],
    ]);
    expect(host.decodeImage).toHaveBeenCalledTimes(1);
  });

  it('requests high smoothing for device-space minification', async () => {
    const img = { width: 64, height: 64 } as CanvasImageSource;
    const { host } = fakeHost(async () => img);
    const replayer = new Replayer(host);
    const frame: Command[] = [
      { op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) },
      { op: 'image', id: 1, x: 0, y: 0, width: 8, height: 8, opacity: 1 },
    ];
    replayer.replay(recorder().ctx, frame);
    await replayer.imagesReady();
    const dest = recorder();
    replayer.replay(dest.ctx, frame);
    expect(dest.calls).toContainEqual(['set', 'imageSmoothingQuality', 'high']);
  });

  it('identical_define_image_does_not_redecode', async () => {
    const { host } = fakeHost();
    const replayer = new Replayer(host);
    const define = (...b: number[]): Command => ({ op: 'defineImage', id: 1, mime: 1, bytes: Uint8Array.from(b) });
    replayer.replay(recorder().ctx, [define(1, 2), define(1, 2)]);
    await replayer.imagesReady();
    replayer.replay(recorder().ctx, [define(1, 2)]);
    expect(host.decodeImage).toHaveBeenCalledTimes(1);
    expect(host.decodeImage).toHaveBeenCalledWith(Uint8Array.of(1, 2), 'jpeg');
    replayer.replay(recorder().ctx, [define(1, 3)]);
    expect(host.decodeImage).toHaveBeenCalledTimes(2);
  });

  it('failed_decode_is_skipped', async () => {
    const { host } = fakeHost(() => Promise.reject(new Error('bad image')));
    const decoded = vi.fn();
    const replayer = new Replayer(host, decoded);
    const frame: Command[] = [
      { op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) },
      { op: 'image', id: 1, x: 0, y: 0, width: 10, height: 10, opacity: 1 },
    ];
    replayer.replay(recorder().ctx, frame);
    await replayer.imagesReady();
    expect(decoded).not.toHaveBeenCalled();
    const r = recorder();
    replayer.replay(r.ctx, frame);
    expect(drawn(r.calls)).toEqual([]);
  });

  it('clear_drops_paths_and_images', async () => {
    const decoded = vi.fn();
    const { host } = fakeHost();
    const replayer = new Replayer(host, decoded);
    replayer.replay(recorder().ctx, [rect, { op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) }]);
    replayer.clear();
    await replayer.imagesReady();
    expect(decoded).not.toHaveBeenCalled();
    const r = recorder();
    replayer.replay(r.ctx, [fill(solid), { op: 'image', id: 1, x: 0, y: 0, width: 1, height: 1, opacity: 1 }]);
    expect(drawn(r.calls)).toEqual([]);
  });

  it('hostile_values_do_not_throw', async () => {
    const stops = [
      { position: 2, argb: 0xffff0000 },
      { position: NaN, argb: 0xff0000ff },
    ];
    const { calls } = run([rect, fill({ kind: 'linear', x0: 0, y0: 0, x1: 1, y1: 0, stops })]);
    expect((calls[1][2] as FakeGradient).stops).toEqual([
      [0, 'rgba(0,0,255,1)'],
      [1, 'rgba(255,0,0,1)'],
    ]);
    const skipped = run([rect, fill({ kind: 'radial', cx: 0, cy: 0, radius: -1, stops }), stroke(0)]);
    expect(drawn(skipped.calls)).toEqual([]);
    const { host, layers } = fakeHost();
    const parent = run([{ op: 'layerBegin', opacity: 3, blend: 0 }, { op: 'layerEnd' }], host);
    expect(layers).toHaveLength(1);
    expect(parent.calls).toContainEqual(['set', 'globalAlpha', 1]);
    // A decoded image with a size that is not > 0 is skipped.
    const replayer = new Replayer(fakeHost().host);
    replayer.replay(recorder().ctx, [{ op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) }]);
    await replayer.imagesReady();
    const image = (width: number, height: number): Command => ({ op: 'image', id: 1, x: 0, y: 0, width, height, opacity: 1 });
    const ok = recorder();
    replayer.replay(ok.ctx, [image(1, 1)]);
    expect(drawn(ok.calls)).toEqual(['drawImage']);
    for (const [w, h] of [[0, 10], [10, -1], [NaN, 10], [Infinity, 10], [10, Infinity]]) {
      const r = recorder();
      replayer.replay(r.ctx, [image(w, h)]);
      expect(drawn(r.calls), `${w}x${h}`).toEqual([]);
    }
    // A non-finite rect is skipped.
    for (const [x, y] of [[NaN, 0], [0, -Infinity]]) {
      const r = recorder();
      replayer.replay(r.ctx, [{ ...image(1, 1), x, y } as Command]);
      expect(drawn(r.calls), `${x},${y}`).toEqual([]);
    }
  });

  it('clip_with_a_non_finite_matrix_is_skipped', () => {
    for (const bad of [NaN, Infinity, -Infinity]) {
      for (let i = 0; i < 6; i++) {
        const m = [1, 0, 0, 1, 0, 0] as [number, number, number, number, number, number];
        m[i] = bad;
        const { calls } = run([rect, { op: 'clipPath', pathId: 1, rule: 0, m }]);
        expect(names(calls), `${bad} at ${i}`).toEqual([]);
      }
    }
  });

  it('skips_degenerate_and_non_finite_paint', () => {
    const two = [
      { position: 0, argb: 0xff00ff00 },
      { position: 1, argb: 0xffff0000 },
    ];
    for (const paint of [
      { kind: 'linear', x0: 0, y0: 0, x1: 1, y1: 0, stops: two.slice(1) },
      { kind: 'linear', x0: NaN, y0: 0, x1: 1, y1: 0, stops: two },
      { kind: 'linear', x0: -3e38, y0: 0, x1: 3e38, y1: 0, stops: two },
      { kind: 'radial', cx: 0, cy: Infinity, radius: 1, stops: two },
      { kind: 'radial', cx: 0, cy: 0, radius: NaN, stops: two },
      { kind: 'radial', cx: 0, cy: 0, radius: 0, stops: two },
    ] as Paint[]) {
      expect(drawn(run([rect, fill(paint)]).calls), JSON.stringify(paint)).toEqual([]);
    }
    for (const t of [NaN, -1, Infinity]) expect(drawn(run([rect, stroke(t)]).calls), `${t}`).toEqual([]);
    // Unknown and freed ids.
    expect(drawn(run([fill(solid), stroke(1)]).calls)).toEqual([]);
    expect(drawn(run([rect, { op: 'freePath', id: 1 }, fill(solid)]).calls)).toEqual([]);
  });

  it('degenerate_gradients_are_a_solid_of_the_last_stop', () => {
    const stops = [
      { position: 1, argb: 0xff00ff00 },
      { position: 0, argb: 0xffff0000 },
    ];
    for (const paint of [
      { kind: 'linear', x0: 5, y0: 5, x1: 5, y1: 5, stops },
      { kind: 'radial', cx: 0, cy: 0, radius: 1 / 32768, stops },
    ] as Paint[]) {
      const { calls } = run([rect, fill(paint)]);
      expect(names(calls)).toEqual(['set fillStyle', 'fill']);
      expect(calls[0][2]).toBe('rgba(0,255,0,1)');
    }
    const radial = run([rect, fill({ kind: 'radial', cx: 1, cy: 2, radius: 3, stops })]).calls;
    expect(radial[0]).toEqual(['createRadialGradient', 1, 2, 0, 1, 2, 3]);
  });

  it('miter_limit_and_stroke_paint', () => {
    const miter = (m: number) => run([rect, stroke(1, m)]).calls.find((c) => c[1] === 'miterLimit')?.[2];
    expect([NaN, Infinity, 0.5, 0, 7].map(miter)).toEqual([4, 4, 1, 1, 7]);
    const stops = [
      { position: 0, argb: 0xff00ff00 },
      { position: 1, argb: 0xffff0000 },
    ];
    const { calls } = run([rect, stroke(1, 4, { kind: 'radial', cx: 0, cy: 0, radius: 5, stops })]);
    expect(calls[0][0]).toBe('createRadialGradient');
    expect(calls[1][1]).toBe('strokeStyle');
  });

  it('paths_start_at_origin_and_stop_at_the_first_short_verb', () => {
    const r = new Replayer(fakeHost().host);
    const ctx = recorder();
    r.replay(ctx.ctx, [
      { op: 'definePath', id: 1, verbs: Uint8Array.of(1, 2, 1), points: Float32Array.of(1, 2, 3, 4, 5, 6, 7, 8, 9) },
      fill(solid),
    ]);
    expect((ctx.calls[1][1] as FakePath2D).calls).toEqual([
      ['moveTo', 0, 0],
      ['lineTo', 1, 2],
      ['bezierCurveTo', 3, 4, 5, 6, 7, 8],
    ]);
  });

  it('clip_to_a_known_empty_path_clips_everything', () => {
    for (const points of [Float32Array.of(), Float32Array.of(0, 0, NaN, 1), Float32Array.of(-3e38, 0, 3e38, 0)]) {
      const empty: Command = { op: 'definePath', id: 1, verbs: Uint8Array.of(0, 1), points };
      const { calls } = run([empty, fill(solid), { op: 'clipPath', pathId: 1, rule: 0, m: [1, 0, 0, 1, 0, 0] }]);
      expect(drawn(calls)).toEqual([]);
      const clip = calls.find((c) => c[0] === 'clip')!;
      expect((clip[1] as FakePath2D).calls).toEqual([]);
    }
    // Unknown id: no clip at all.
    expect(run([{ op: 'clipPath', pathId: 9, rule: 0, m: [1, 0, 0, 1, 0, 0] }]).calls).toEqual([]);
  });
});

describe('mask pixel replay', () => {
  const rectPath = (id: number, w: number, h: number): Command => ({
    op: 'definePath',
    id,
    verbs: Uint8Array.of(0, 1, 1, 1, 3),
    points: Float32Array.of(-w / 2, -h / 2, w / 2, -h / 2, w / 2, h / 2, -w / 2, h / 2),
  });
  const tr = (tx: number, ty: number): Command => ({ op: 'transform', m: [1, 0, 0, 1, tx, ty] });
  const solidFill = (pathId: number, argb: number): Command => ({
    op: 'fill',
    pathId,
    rule: 0,
    paint: { kind: 'solid', argb },
  });
  const canvasHost: ReplayHost = {
    createLayer: (w, h) => createCanvas(w, h).getContext('2d') as unknown as Ctx2D,
    decodeImage: async () => ({}) as CanvasImageSource,
  };
  let prevPath2D: unknown;
  beforeAll(() => {
    prevPath2D = globalThis.Path2D;
    globalThis.Path2D = CanvasPath2D as unknown as typeof Path2D;
  });
  afterAll(() => {
    globalThis.Path2D = prevPath2D as typeof Path2D;
  });

  const renderPx = (cmds: Command[], x: number, y: number, w = 12, h = 12): number[] => {
    const canvas = createCanvas(w, h);
    const ctx = canvas.getContext('2d') as unknown as Ctx2D;
    new Replayer(canvasHost).replay(ctx, cmds);
    const d = (ctx as unknown as { getImageData: (a: number, b: number, c: number, d: number) => ImageData }).getImageData(
      x,
      y,
      1,
      1,
    ).data;
    return [d[0], d[1], d[2], d[3]];
  };

  it('replays_all_4_mask_modes_and_luminance_alpha_preservation', () => {
    const runMode = (mode: MaskMode, maskArgb: number) => [
      rectPath(1, 4, 4),
      rectPath(2, 12, 12),
      { op: 'maskBegin', mode } as Command,
      { op: 'save' } as Command,
      tr(6, 6),
      solidFill(1, maskArgb),
      { op: 'restore' } as Command,
      { op: 'maskContent' } as Command,
      { op: 'save' } as Command,
      tr(6, 6),
      solidFill(2, 0xffff0000),
      { op: 'restore' } as Command,
      { op: 'maskEnd' } as Command,
    ];
    expect(renderPx(runMode(0, 0x80ffffff), 6, 6)[3]).toBeGreaterThanOrEqual(126);
    expect(renderPx(runMode(0, 0x80ffffff), 6, 6)[3]).toBeLessThanOrEqual(130);
    expect(renderPx(runMode(0, 0x80ffffff), 1, 1)[3]).toBe(0);
    expect(renderPx(runMode(2, 0x80ffffff), 6, 6)[3]).toBeGreaterThanOrEqual(125);
    expect(renderPx(runMode(2, 0x80ffffff), 6, 6)[3]).toBeLessThanOrEqual(129);
    expect(renderPx(runMode(2, 0x80ffffff), 1, 1)).toEqual([255, 0, 0, 255]);

    for (const [mode, argb, wantA] of [
      [1, 0xffffffff, 255],
      [1, 0xff00ff00, 182],
      [1, 0x80ffffff, 128],
      [1, 0x80ff0000, 27],
      [1, 0xff000000, 0],
      [3, 0xff000000, 255],
    ] as const) {
      const p = renderPx(runMode(mode, argb), 6, 6);
      expect(Math.abs(p[3] - wantA), `mode=${mode} argb=${argb.toString(16)} got=${p}`).toBeLessThanOrEqual(2);
    }
  });

  it('isolates_internal_transform_clip_preserves_outer_clip_and_nests_masks', () => {
    // Outer clip [0..8, 0..8]; mask spans [3..11, 3..11] and leaves un-restored transform(4,4) + clip [2..6, 2..6]
    const outerAndIso: Command[] = [
      rectPath(1, 8, 8),
      rectPath(2, 12, 12),
      rectPath(3, 4, 4),
      { op: 'save' },
      { op: 'clipPath', pathId: 1, rule: 0, m: [1, 0, 0, 1, 4, 4] },
      { op: 'maskBegin', mode: 0 },
      { op: 'save' },
      tr(7, 7),
      solidFill(1, 0xffffffff),
      { op: 'restore' },
      tr(4, 4),
      { op: 'clipPath', pathId: 3, rule: 0, m: [1, 0, 0, 1, 0, 0] },
      { op: 'maskContent' },
      tr(6, 6),
      solidFill(2, 0xffff0000),
      { op: 'maskEnd' },
      { op: 'restore' },
    ];
    expect(renderPx(outerAndIso, 3, 3)).toEqual([255, 0, 0, 255]); // fails if mask transform leaked
    expect(renderPx(outerAndIso, 7, 7)).toEqual([255, 0, 0, 255]); // fails if mask internal clip leaked
    expect(renderPx(outerAndIso, 1, 1)).toEqual([0, 0, 0, 0]); // outside mask
    expect(renderPx(outerAndIso, 9, 9)).toEqual([0, 0, 0, 0]); // outside outer clip

    const nested: Command[] = [
      rectPath(1, 10, 10),
      rectPath(2, 4, 4),
      { op: 'maskBegin', mode: 0 },
      tr(5, 5),
      solidFill(1, 0xffffffff),
      { op: 'maskContent' },
      { op: 'maskBegin', mode: 0 },
      tr(6, 6),
      solidFill(2, 0xffffffff),
      { op: 'maskContent' },
      tr(6, 6),
      solidFill(1, 0xff00ff00),
      { op: 'maskEnd' },
      { op: 'maskEnd' },
    ];
    expect(renderPx(nested, 6, 6)).toEqual([0, 255, 0, 255]);
    expect(renderPx(nested, 2, 2)).toEqual([0, 0, 0, 0]);
  });
});
