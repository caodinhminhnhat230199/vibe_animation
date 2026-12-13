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
  calls: [] as unknown[][],
  events: [] as string[],
  number: undefined as number | undefined,
  inputsJson: '[]',
  dom: new Map<string, (e: unknown) => void>(),
}));

vi.mock('../src/bridge/wasm', () => ({
  ensureWasm: async () => undefined,
  WasmFile: { load: () => ({ free: () => h.freed++ }) },
  drawListView: () => {
    h.drawCalls++;
    h.calls.push(['draw']);
    return new Uint8Array();
  },
  WasmInstance: class {
    advance(dt: number) {
      h.calls.push(['advance', dt]);
      return false;
    }
    events() {
      h.calls.push(['events']);
      return h.events.shift() ?? '[]';
    }
    pointer(...a: number[]) {
      h.calls.push(['pointer', ...a]);
      return true;
    }
    set_bool(name: string, value: boolean) {
      h.calls.push(['set_bool', name, value]);
      return name !== 'nope';
    }
    set_number(name: string, value: number) {
      h.calls.push(['set_number', name, value]);
      return name !== 'nope';
    }
    fire_trigger(name: string) {
      h.calls.push(['fire_trigger', name]);
      return name !== 'nope';
    }
    get_bool() {
      return undefined;
    }
    get_number() {
      return h.number;
    }
    inputs() {
      return h.inputsJson;
    }
    reset() {
      h.calls.push(['reset']);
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
    addEventListener: (type: string, fn: (e: unknown) => void) => h.dom.set(type, fn),
    removeEventListener: (type: string, fn: (e: unknown) => void) => {
      if (h.dom.get(type) === fn) h.dom.delete(type);
    },
  } as unknown as HTMLCanvasElement;
}

beforeEach(() => {
  Object.assign(h, { ticks: [], starts: 0, stops: 0, adds: 0, freed: 0, drawCalls: 0, replays: [], decoded: undefined, cleared: 0, decodeError: undefined, resized: [], layoutReads: 0, calls: [], events: [], number: undefined, inputsJson: '[]', dom: new Map() });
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

const pointers = () => h.calls.filter((c) => c[0] === 'pointer');
const fire = (type: string, e: object = {}) => h.dom.get(type)!({ type, offsetX: 0, offsetY: 0, pointerType: 'mouse', ...e });

describe('VbiePlayer pointer forwarding', () => {
  it('forwards_dom_pointers_in_backing_store_pixels', async () => {
    vi.stubGlobal('window', { devicePixelRatio: 2 });
    const p = await make();
    fire('pointermove', { offsetX: 25, offsetY: 10 }); // before the first render: size unknown
    expect(pointers()).toEqual([]);
    h.ticks[0](0.016);
    fire('pointermove', { offsetX: 25, offsetY: 10 });
    expect(pointers()).toEqual([['pointer', 2, 50, 20]]);
    p.destroy();
  });

  it('sends_nothing_at_zero_size', async () => {
    const p = await make();
    h.ticks[0](0.016);
    size = { w: 0, h: 50 };
    h.resized[0]();
    fire('pointerdown', { offsetX: 5, offsetY: 5 });
    expect(pointers()).toEqual([]);
    p.destroy();
  });

  it('touch_up_also_leaves', async () => {
    const p = await make();
    h.ticks[0](0.016);
    fire('pointerup', { offsetX: 4, offsetY: 6, pointerType: 'touch' });
    expect(pointers()).toEqual([
      ['pointer', 1, 4, 6],
      ['pointer', 3, 4, 6],
    ]);
    p.destroy();
  });

  it('destroy_removes_pointer_listeners', async () => {
    const p = await make();
    expect([...h.dom.keys()].sort()).toEqual(['pointercancel', 'pointerdown', 'pointerleave', 'pointermove', 'pointerup']);
    p.destroy();
    expect(h.dom.size).toBe(0);
  });
});

describe('VbiePlayer events', () => {
  it('drains_events_each_tick_in_order', async () => {
    const p = await make();
    const got: string[] = [];
    const gone: string[] = [];
    p.on('event', (e) => got.push(`${e.name}:${e.payload}`));
    p.on('event', (e) => gone.push(e.name))();
    h.events.push('[{"name":"a","payload":""},{"name":"b","payload":"x"}]');
    h.ticks[0](0.016);
    h.ticks[0](0.016);
    expect(got).toEqual(['a:', 'b:x']);
    expect(gone).toEqual([]);
    expect(h.calls.map((c) => c[0])).toEqual(['advance', 'draw', 'events', 'advance', 'events']);
    p.destroy();
    const q = await make(); // no listeners: still drained so the core queue never fills
    h.ticks[1](0.016);
    expect(h.calls.at(-1)).toEqual(['events']);
    q.destroy();
  });

  it('a_throwing_listener_does_not_starve_others', async () => {
    const thrown: (() => void)[] = [];
    vi.stubGlobal('queueMicrotask', (f: () => void) => thrown.push(f));
    const p = await make();
    const got: string[] = [];
    p.on('event', () => {
      throw new Error('boom');
    });
    p.on('event', (e) => got.push(e.name));
    h.events.push('[{"name":"a","payload":""},{"name":"b","payload":""}]');
    expect(() => h.ticks[0](0.016)).not.toThrow();
    expect(got).toEqual(['a', 'b']);
    expect(thrown).toHaveLength(2);
    expect(thrown[0]).toThrow('boom');
    p.destroy();
    vi.unstubAllGlobals();
  });

  it('destroy_inside_an_event_listener_stops_delivery', async () => {
    const p = await make();
    const second: string[] = [];
    p.on('event', () => p.destroy());
    p.on('event', (e) => second.push(e.name));
    h.events.push('[{"name":"a","payload":""},{"name":"b","payload":""}]');
    expect(() => h.ticks[0](0.016)).not.toThrow();
    expect(second).toEqual([]);
    const advances = h.calls.filter((c) => c[0] === 'advance').length;
    h.ticks[0](0.016);
    expect(h.calls.filter((c) => c[0] === 'advance')).toHaveLength(advances);
  });
});

describe('VbiePlayer inputs', () => {
  it('inputs_delegate_and_warn_once', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const p = await make();
    p.setBool('hover', true);
    p.setNumber('level', 0.5);
    p.fireTrigger('go');
    expect(h.calls.filter((c) => c[0] !== 'draw')).toEqual([
      ['set_bool', 'hover', true],
      ['set_number', 'level', 0.5],
      ['fire_trigger', 'go'],
    ]);
    expect(warn).not.toHaveBeenCalled();
    p.setBool('nope', true);
    p.setBool('nope', true);
    p.fireTrigger('nope');
    expect(warn).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledWith('vbie: unknown input "nope"');
    h.number = 0.25;
    expect(p.getNumber('x')).toBe(0.25);
    expect(p.getBool('x')).toBeUndefined();
    h.inputsJson = '[{"name":"hover","type":"bool","value":false},{"name":"go","type":"trigger"}]';
    expect(p.inputs()).toEqual([
      { name: 'hover', type: 'bool', value: false },
      { name: 'go', type: 'trigger' },
    ]);
    p.destroy();
    expect(() => {
      p.setBool('hover', true);
      p.pointer('down', 1, 1);
      p.reset();
    }).not.toThrow();
    expect(p.getNumber('x')).toBeUndefined();
    expect(p.inputs()).toEqual([]);
    warn.mockRestore();
  });

  it('reset_redraws_a_paused_player', async () => {
    const p = await make();
    h.ticks[0](0.016);
    p.pause();
    const draws = h.drawCalls;
    p.reset();
    expect(h.calls.slice(-2)).toEqual([['reset'], ['draw']]);
    expect(h.drawCalls).toBe(draws + 1);
    p.destroy();
  });
});
