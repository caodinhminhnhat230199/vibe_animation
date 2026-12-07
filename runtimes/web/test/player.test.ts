import { beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({
  ticks: [] as ((dt: number) => void)[],
  starts: 0,
  stops: 0,
  freed: 0,
  drawCalls: 0,
  replays: 0,
}));

vi.mock('../src/bridge/wasm', () => ({
  ensureWasm: async () => undefined,
  WasmFile: { load: () => ({ free: () => h.freed++ }) },
  WasmInstance: class {
    advance() {
      return false;
    }
    draw_list() {
      h.drawCalls++;
      return new Uint8Array();
    }
    free() {
      h.freed++;
    }
  },
}));
vi.mock('../src/player/loop', () => ({
  FrameLoop: class {
    constructor(tick: (dt: number) => void) {
      h.ticks.push(tick);
    }
    start() {
      h.starts++;
    }
    stop() {
      h.stops++;
    }
  },
}));
vi.mock('../src/render/decode', () => ({ decode: () => [] }));
vi.mock('../src/render/replay', () => ({
  PathCache: class {
    clear() {}
  },
  replay: () => h.replays++,
}));

import { VbiePlayer } from '../src/api/player';

let size = { w: 100, h: 50 };

function canvas() {
  const ctx = { setTransform() {}, clearRect() {} };
  return {
    getContext: () => ctx,
    get clientWidth() {
      return size.w;
    },
    get clientHeight() {
      return size.h;
    },
    width: 0,
    height: 0,
  } as unknown as HTMLCanvasElement;
}

beforeEach(() => {
  Object.assign(h, { ticks: [], starts: 0, stops: 0, freed: 0, drawCalls: 0, replays: 0 });
  size = { w: 100, h: 50 };
  vi.stubGlobal('window', { devicePixelRatio: 1 });
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
  vi.stubGlobal('IntersectionObserver', class { observe() {} disconnect() {} });
});

const make = () => VbiePlayer.create({ canvas: canvas(), bytes: new Uint8Array([1]) });

describe('VbiePlayer lifecycle', () => {
  it('play_pause_after_destroy_are_noops_and_destroy_is_idempotent', async () => {
    const p = await make();
    p.destroy();
    const starts = h.starts;
    const freed = h.freed;
    p.play();
    p.pause();
    p.destroy();
    expect(h.starts).toBe(starts);
    expect(h.freed).toBe(freed);
  });
});

describe('VbiePlayer zero-size canvas', () => {
  it('skips_draw_at_zero_size_and_draws_once_sized', async () => {
    size = { w: 0, h: 50 };
    const p = await make();
    h.ticks[0](0.016);
    expect(h.drawCalls).toBe(0);
    size = { w: 100, h: 50 };
    h.ticks[0](0.016);
    expect(h.drawCalls).toBe(1);
    expect(h.replays).toBe(1);
    p.destroy();
  });
});
