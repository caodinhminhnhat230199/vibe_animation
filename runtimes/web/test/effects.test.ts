import { createCanvas, Path2D as CanvasPath2D } from '@napi-rs/canvas';
import { expect, it, vi } from 'vitest';
import { debugDump, decode, type Command, type EffectStackItem } from '../src/render/decode';
import { applyEffectStack, applyEffectStackGpu, gpuStack } from '../src/render/effects';
import { Replayer, type Ctx2D } from '../src/render/replay';

const wire = Uint8Array.of(0x13, 0, 0, 128, 63, 0, 2, 0, 0, 128, 64, 255, 223, 0, 255, 0x0d);

it('decodes the effect layer and rejects malformed effect tags', () => {
  expect(debugDump(decode(wire))).toBe('EFFECT_BEGIN 1.000 normal glow 4.000 #FF00DFFF\nLAYER_END\n');
  const malformed = wire.slice();
  malformed[6] = 0;
  expect(() => decode(malformed)).toThrow('unknown effect 0 at offset 6');
  expect(() => decode(wire.slice(0, 12))).toThrow('buffer truncated at offset 11');
});

it.each([1, 2] as const)('isolates and filters effect %d before applying opacity', (effect) => {
  vi.stubGlobal('Path2D', CanvasPath2D);
  try {
    const canvas = createCanvas(32, 32).getContext('2d');
    const replayer = new Replayer({
      createLayer: (width, height) => createCanvas(width, height).getContext('2d') as unknown as Ctx2D,
      decodeImage: () => Promise.reject(new Error('unexpected image')),
    });
    const commands: Command[] = [
      { op: 'definePath', id: 1, verbs: Uint8Array.of(0, 1, 1, 1, 3),
        points: Float32Array.of(12, 12, 20, 12, 20, 20, 12, 20) },
      { op: 'effectBegin', opacity: 0.5, blend: 0, effect, sigma: 3, tint: 0xff00ff00 },
      { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
      { op: 'layerEnd' },
    ];
    replayer.replay(canvas as unknown as Ctx2D, commands);
    const sample = (x: number) => Array.from(canvas.getImageData(x, 16, 1, 1).data);
    const center = sample(16);
    const fringe = sample(10);
    expect(sample(0)).toEqual([0, 0, 0, 0]);
    expect(center.slice(0, 3)).toEqual([255, 0, 0]);
    expect(center[3]).toBeLessThanOrEqual(128);
    expect(center[3] === 128).toBe(effect === 2);
    expect(fringe.slice(0, 3)).toEqual(effect === 2 ? [0, 255, 0] : [255, 0, 0]);
    expect(fringe[3]).toBeGreaterThan(8);
  } finally {
    vi.unstubAllGlobals();
  }
});

it.each([1, 2] as const)('captures effect %d outside an ancestor clip and composites through it', (effect) => {
  vi.stubGlobal('Path2D', CanvasPath2D);
  try {
    const canvas = createCanvas(40, 40).getContext('2d');
    const replayer = new Replayer({
      createLayer: (width, height) => createCanvas(width, height).getContext('2d') as unknown as Ctx2D,
      decodeImage: () => Promise.reject(new Error('unexpected image')),
    });
    const rectPath = (id: number, cx: number, cy: number, w: number, h: number): Command => {
      const [l, t, r, b] = [cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2];
      return { op: 'definePath', id, verbs: Uint8Array.of(0, 1, 1, 1, 3), points: Float32Array.of(l, t, r, t, r, b, l, b) };
    };
    const commands: Command[] = [
      rectPath(1, 24, 20, 8, 8),
      rectPath(2, 10, 20, 20, 40),
      rectPath(3, 30, 6, 4, 4),
      { op: 'clipPath', pathId: 2, rule: 0, m: [1, 0, 0, 1, 0, 0] },
      { op: 'effectBegin', opacity: 1, blend: 0, effect, sigma: 2, tint: 0xff0000ff },
      { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
      { op: 'layerEnd' },
      { op: 'fill', pathId: 3, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
    ];
    replayer.replay(canvas as unknown as Ctx2D, commands);
    const sample = (x: number, y: number) => Array.from(canvas.getImageData(x, y, 1, 1).data);
    const spill = sample(19, 20);
    expect(spill[effect === 2 ? 2 : 0]).toBeGreaterThan(50);
    expect(spill[effect === 2 ? 0 : 2]).toBe(0);
    expect(spill[3]).toBeGreaterThan(50);
    expect(sample(20, 20)).toEqual([0, 0, 0, 0]);
    expect(sample(30, 6)).toEqual([0, 0, 0, 0]);
  } finally {
    vi.unstubAllGlobals();
  }
});

it('uses fast GPU filter effects when host.gpuEffects is enabled without CPU pixel readback', () => {
  vi.stubGlobal('Path2D', CanvasPath2D);
  try {
    const canvas = createCanvas(32, 32).getContext('2d');
    let layerReads = 0;
    const replayer = new Replayer({
      gpuEffects: true,
      createLayer: (width, height) => {
        const layer = createCanvas(width, height).getContext('2d') as unknown as Ctx2D & {
          getImageData: (...a: unknown[]) => ImageData;
        };
        const orig = layer.getImageData.bind(layer);
        layer.getImageData = (...a: unknown[]) => {
          layerReads++;
          return orig(...a);
        };
        return layer;
      },
      decodeImage: () => Promise.reject(new Error('unexpected image')),
    });
    const commands: Command[] = [
      { op: 'definePath', id: 1, verbs: Uint8Array.of(0, 1, 1, 1, 3),
        points: Float32Array.of(12, 12, 20, 12, 20, 20, 12, 20) },
      { op: 'effectBegin', opacity: 1, blend: 0, effect: 2, sigma: 3, tint: 0xff00ff00 },
      { op: 'fill', pathId: 1, rule: 0, paint: { kind: 'solid', argb: 0xffff0000 } },
      { op: 'layerEnd' },
    ];
    replayer.replay(canvas as unknown as Ctx2D, commands);
    expect(layerReads).toBe(0);
    const center = Array.from(canvas.getImageData(16, 16, 1, 1).data);
    expect(center[0]).toBeGreaterThan(200);
    expect(center[3]).toBeGreaterThan(200);
  } finally {
    vi.unstubAllGlobals();
  }
});

const stackItem = (kind: number, more: Partial<EffectStackItem> = {}): EffectStackItem =>
  ({ kind, sigma: 4, offsetX: 0, offsetY: 0, spread: 0, color: 0xc02060ff, ...more }) as EffectStackItem;

it.each<[string, EffectStackItem[]]>([
  ['blur', [stackItem(1)]],
  ['glow', [stackItem(2)]],
  ['drop shadow', [stackItem(3, { offsetX: 6, offsetY: -5 })]],
  ['inner shadow', [stackItem(4, { offsetX: 3, offsetY: 4 })]],
  ['inner shadow without blur', [stackItem(4, { sigma: 0, offsetX: 5 })]],
  ['background blur', [stackItem(5)]],
  ['several at once', [stackItem(4), stackItem(3, { offsetY: 5 }), stackItem(2)]],
])('draws an effect stack on the GPU like the reference: %s', (_, effects) => {
  const layer = () => createCanvas(80, 80).getContext('2d');
  const scene = () => {
    const [ctx, parent] = [layer(), layer()];
    parent.fillStyle = '#ffcc00';
    parent.fillRect(0, 0, 40, 80);
    ctx.fillStyle = '#ff2828'; // on a clear layer the reference draws an inner shadow a little stronger
    ctx.fillRect(24, 24, 32, 32);
    return [ctx, parent] as unknown as [Ctx2D, Ctx2D];
  };
  const [cpu, cpuParent] = scene();
  applyEffectStack(cpu, cpuParent, effects);
  const [gpu, gpuParent] = scene();
  gpu.getImageData = () => { throw new Error('read back'); };
  expect(gpuStack(effects)).toBe(true);
  applyEffectStackGpu(gpu, gpuParent, layer() as unknown as Ctx2D, layer() as unknown as Ctx2D, effects);
  delete (gpu as Partial<Ctx2D>).getImageData;
  const [a, b] = [cpu, gpu].map((ctx) => ctx.getImageData(0, 0, 80, 80).data);
  let worst = 0;
  for (let i = 0; i < a.length; i += 4) {
    // Premultiplied: the color of a nearly clear pixel is not visible.
    for (let c = 0; c < 4; c++) {
      const value = (d: Uint8ClampedArray) => (c === 3 ? d[i + 3] : (d[i + c] * d[i + 3]) / 255);
      worst = Math.max(worst, Math.abs(value(a) - value(b)));
    }
  }
  expect(worst).toBeLessThanOrEqual(10); // a Gaussian against three box passes
});

it('leaves an effect with spread to the reference', () => {
  expect(gpuStack([stackItem(4, { spread: 3 })])).toBe(false);
  expect(gpuStack([stackItem(1, { spread: 3 })])).toBe(true);
});
