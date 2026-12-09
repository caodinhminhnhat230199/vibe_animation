import { readFileSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { decode, type Command, type Paint } from '../src/render/decode';
import { Replayer, type Ctx2D, type ReplayHost } from '../src/render/replay';

const golden = new URL('../../../fixtures/golden/', import.meta.url);

type Call = unknown[];

// Path2D does not exist in Node; this one records its calls.
class FakePath2D {
  calls: Call[] = [];
  moveTo(...a: number[]) {
    this.calls.push(['moveTo', ...a]);
  }
  lineTo(...a: number[]) {
    this.calls.push(['lineTo', ...a]);
  }
  bezierCurveTo(...a: number[]) {
    this.calls.push(['bezierCurveTo', ...a]);
  }
  closePath() {
    this.calls.push(['closePath']);
  }
}
globalThis.Path2D = FakePath2D as unknown as typeof Path2D;

class FakeGradient {
  stops: Call[] = [];
  addColorStop(offset: number, color: string) {
    if (!(offset >= 0 && offset <= 1)) throw new RangeError('offset'); // like Canvas2D
    this.stops.push([offset, color]);
  }
}

/** Methods push `[name, ...args]`, property sets push `['set', name, value]`. */
function recorder(width = 100, height = 50) {
  const calls: Call[] = [];
  const own: Record<string, unknown> = {
    canvas: { width, height },
    getTransform: () => {
      calls.push(['getTransform']);
      return { a: 2, b: 0, c: 0, d: 2, e: 3, f: 4 };
    },
    createLinearGradient: (...a: number[]) => {
      calls.push(['createLinearGradient', ...a]);
      return new FakeGradient();
    },
    createRadialGradient: (...a: number[]) => {
      calls.push(['createRadialGradient', ...a]);
      return new FakeGradient();
    },
  };
  const ctx = new Proxy(own, {
    get: (t, k) =>
      typeof k !== 'string' ? undefined : k in t ? t[k] : (...a: unknown[]) => void calls.push([k, ...a]),
    set: (_, k, v) => {
      calls.push(['set', k, v]);
      return true;
    },
  });
  return { ctx: ctx as unknown as Ctx2D, calls, canvas: own.canvas };
}

function fakeHost(decodeImage: ReplayHost['decodeImage'] = async () => ({}) as CanvasImageSource) {
  const layers: ReturnType<typeof recorder>[] = [];
  const host: ReplayHost = {
    createLayer: (w, h) => {
      const r = recorder(w, h);
      layers.push(r);
      return r.ctx;
    },
    decodeImage: vi.fn(decodeImage),
  };
  return { host, layers };
}

const names = (calls: Call[]) => calls.map((c) => (c[0] === 'set' ? `set ${c[1]}` : c[0]));
const rect: Command = {
  op: 'definePath',
  id: 1,
  verbs: Uint8Array.of(0, 1, 1, 1, 3),
  points: Float32Array.of(0, 0, 10, 0, 10, 10, 0, 10),
};
const fill = (paint: Paint): Command => ({ op: 'fill', pathId: 1, rule: 0, paint });
const solid: Paint = { kind: 'solid', argb: 0xff000000 };
const stroke = (thickness: number, miterLimit = 4, paint: Paint = solid): Command => ({
  op: 'stroke',
  pathId: 1,
  thickness,
  cap: 1,
  join: 1,
  miterLimit,
  paint,
});
const run = (cmds: Command[], host = fakeHost().host) => {
  const r = recorder();
  new Replayer(host).replay(r.ctx, cmds);
  return r;
};
const drawn = (calls: Call[]) => names(calls).filter((n) => ['fill', 'stroke', 'drawImage'].includes(n as string));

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
    expect(layers).toHaveLength(2);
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
    const frame = [rect, { op: 'layerBegin', opacity: 0.5, blend: 1 }, fill(solid), { op: 'layerEnd' }] as Command[];
    const parent = recorder();
    replayer.replay(parent.ctx, frame);
    expect(layers).toHaveLength(1);
    const layer = layers[0];
    expect(layer.canvas).toEqual({ width: 100, height: 50 });
    expect(names(layer.calls)).toEqual(['setTransform', 'clearRect', 'save', 'setTransform', 'set fillStyle', 'fill', 'restore']);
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

  it('hostile_values_do_not_throw', () => {
    const stops = [
      { position: 2, argb: 0xffff0000 },
      { position: NaN, argb: 0xff0000ff },
    ];
    const { calls } = run([rect, fill({ kind: 'linear', x0: 0, y0: 0, x1: 1, y1: 0, stops })]);
    expect((calls[1][2] as FakeGradient).stops).toEqual([
      [0, 'rgba(0,0,255,1)'],
      [1, 'rgba(255,0,0,1)'],
    ]);
    const skipped = run([
      rect,
      fill({ kind: 'radial', cx: 0, cy: 0, radius: -1, stops }),
      stroke(0),
      { op: 'defineImage', id: 1, mime: 0, bytes: Uint8Array.of(1) },
      { op: 'image', id: 1, x: 0, y: 0, width: 0, height: 10, opacity: 1 },
    ]);
    expect(drawn(skipped.calls)).toEqual([]);
    const { host, layers } = fakeHost();
    const parent = run([{ op: 'layerBegin', opacity: 3, blend: 0 }, { op: 'layerEnd' }], host);
    expect(layers).toHaveLength(1);
    expect(parent.calls).toContainEqual(['set', 'globalAlpha', 1]);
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
