import { beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({
  ticks: [] as ((dt: number) => void)[],
  starts: 0,
  stops: 0,
  adds: 0,
  freed: 0,
  drawCalls: 0,
  replays: [] as unknown[][],
  decoded: undefined as undefined | (() => void),
  cleared: 0,
  decodeError: undefined as undefined | Error,
  resized: [] as (() => void)[],
  layoutReads: 0,
}));

vi.mock('../src/bridge/wasm', () => ({
  ensureWasm: async () => undefined,
  WasmFile: { load: () => ({ free: () => h.freed++ }) },
  drawListView: () => {
    h.drawCalls++;
    return new Uint8Array();
  },
  WasmInstance: class {
    advance() {
      return false;
    }
    free() {
      h.freed++;
    }
  },
}));
vi.mock('../src/player/ticker', () => ({
  sharedTicker: {
    add: (tick: (dt: number) => void) => {
      h.adds++;
      h.starts++;
      h.ticks.push(tick);
      return () => h.stops++;
    },
  },
}));
vi.mock('../src/render/decode', () => {
  class DecodeError extends Error {
    commands = [{ op: 'save' }];
  }
  return {
    DecodeError,
    decode: () => {
      if (h.decodeError) throw h.decodeError;
      return [];
    },
  };
});
vi.mock('../src/render/replay', () => ({
  Replayer: class {
    constructor(_host: unknown, decoded: () => void) {
      h.decoded = decoded;
    }
    replay(_ctx: unknown, cmds: unknown[]) {
      h.replays.push(cmds);
    }
    clear() {
      h.cleared++;
    }
  },
}));

import { DecodeError } from '../src/render/decode';

import { VbiePlayer } from '../src/api/player';

let size = { w: 100, h: 50 };

function canvas() {
  const ctx = { setTransform() {}, clearRect() {} };
  return {
    getContext: () => ctx,
    get clientWidth() {
      h.layoutReads++;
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
  Object.assign(h, { ticks: [], starts: 0, stops: 0, adds: 0, freed: 0, drawCalls: 0, replays: [], decoded: undefined, cleared: 0, decodeError: undefined, resized: [], layoutReads: 0 });
  size = { w: 100, h: 50 };
  vi.stubGlobal('window', { devicePixelRatio: 1 });
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(cb: () => void) {
        h.resized.push(cb);
      }
      observe() {}
      disconnect() {}
    },
  );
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
    h.resized[0]();
    h.ticks[0](0.016);
    expect(h.drawCalls).toBe(1);
    expect(h.replays).toHaveLength(1);
    p.destroy();
    expect(h.cleared).toBe(1);
  });
});

describe('VbiePlayer size', () => {
  it('reads_layout_on_resize_only_not_every_tick', async () => {
    const p = await make();
    const reads = h.layoutReads;
    for (let i = 0; i < 3; i++) h.ticks[0](0.016);
    expect(h.layoutReads).toBe(reads);
    size = { w: 40, h: 20 };
    h.resized[0]();
    h.ticks[0](0.016);
    expect(h.layoutReads).toBe(reads + 1);
    vi.stubGlobal('window', { devicePixelRatio: 2 }); // DPR is read per frame (no layout)
    h.ticks[0](0.016);
    expect(h.layoutReads).toBe(reads + 1);
    expect(h.drawCalls).toBe(3); // first frame, resize, DPR change
    p.destroy();
  });
});

describe('VbiePlayer replay', () => {
  it('image_decode_redraws_a_paused_player', async () => {
    const p = await make();
    h.ticks[0](0.016);
    p.pause();
    expect(h.drawCalls).toBe(1);
    h.decoded!();
    expect(h.drawCalls).toBe(2);
    p.destroy();
  });

  it('decode_error_replays_the_commands_before_it', async () => {
    h.decodeError = new DecodeError('unknown opcode 0x7f at offset 1');
    const p = await make();
    expect(() => h.ticks[0](0.016)).not.toThrow();
    expect(h.replays).toEqual([[{ op: 'save' }]]);
    p.destroy();
  });
});

describe('VbiePlayer ticker', () => {
  it('players_share_one_ticker', async () => {
    const ps = await Promise.all([make(), make(), make()]);
    expect(h.adds).toBe(3);
    ps.forEach((p) => p.destroy());
    expect(h.stops).toBe(3);
  });
});

describe('VbiePlayer destroyed mid-frame', () => {
  it('destroyed_player_is_not_advanced_by_a_later_tick', async () => {
    const a = await make();
    const b = await make();
    h.ticks[1](0.016); // B ticks once while alive
    const draws = h.drawCalls;
    b.destroy();
    h.ticks[1](0.016); // snapshot still calls B's tick
    expect(h.drawCalls).toBe(draws);
    a.destroy();
  });
});
