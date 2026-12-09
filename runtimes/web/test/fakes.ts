import { vi } from 'vitest';
import type { Command, Paint } from '../src/render/decode';
import { Replayer, type Ctx2D, type ReplayHost } from '../src/render/replay';

export type Call = unknown[];

// Path2D does not exist in Node; this one records its calls.
export class FakePath2D {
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

export class FakeGradient {
  stops: Call[] = [];
  addColorStop(offset: number, color: string) {
    if (!(offset >= 0 && offset <= 1)) throw new RangeError('offset'); // like Canvas2D
    this.stops.push([offset, color]);
  }
}

/** Methods push `[name, ...args]`, property sets push `['set', name, value]`; `throwOn` throws after recording. */
export function recorder(width = 100, height = 50, throwOn?: string) {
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
      typeof k !== 'string'
        ? undefined
        : k in t
          ? t[k]
          : (...a: unknown[]) => {
              calls.push([k, ...a]);
              if (k === throwOn) throw new Error(`${k} failed`);
            },
    set: (_, k, v) => {
      calls.push(['set', k, v]);
      return true;
    },
  });
  return { ctx: ctx as unknown as Ctx2D, calls, canvas: own.canvas };
}

export function fakeHost(decodeImage: ReplayHost['decodeImage'] = async () => ({}) as CanvasImageSource) {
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

export const names = (calls: Call[]) => calls.map((c) => (c[0] === 'set' ? `set ${c[1]}` : c[0]));
export const rect: Command = {
  op: 'definePath',
  id: 1,
  verbs: Uint8Array.of(0, 1, 1, 1, 3),
  points: Float32Array.of(0, 0, 10, 0, 10, 10, 0, 10),
};
export const fill = (paint: Paint): Command => ({ op: 'fill', pathId: 1, rule: 0, paint });
export const solid: Paint = { kind: 'solid', argb: 0xff000000 };
export const stroke = (thickness: number, miterLimit = 4, paint: Paint = solid): Command => ({
  op: 'stroke',
  pathId: 1,
  thickness,
  cap: 1,
  join: 1,
  miterLimit,
  paint,
});
export const run = (cmds: Command[], host = fakeHost().host) => {
  const r = recorder();
  new Replayer(host).replay(r.ctx, cmds);
  return r;
};
export const drawn = (calls: Call[]) => names(calls).filter((n) => ['fill', 'stroke', 'drawImage'].includes(n as string));
