import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { canvas, h, size } from './player-harness';

vi.mock('../src/bridge/wasm', async () => (await import('./player-harness')).wasmMock);
vi.mock('../src/player/ticker', async () => (await import('./player-harness')).tickerMock);
vi.mock('../src/render/decode', async () => (await import('./player-harness')).decodeMock);
vi.mock('../src/render/replay', async () => (await import('./player-harness')).replayMock);

import { DecodeError } from '../src/render/decode';

import { VbiePlayer } from '../src/api/player';

beforeEach(() => {
  Object.assign(h, { ticks: [], starts: 0, stops: 0, adds: 0, freed: 0, drawCalls: 0, replays: [], decoded: undefined, cleared: 0, decodeError: undefined, resized: [], layoutReads: 0, calls: [], events: [], number: undefined, textValues: new Map([['label', 'Hello']]), inputsJson: '[]', dom: new Map() });
  Object.assign(size, { w: 100, h: 50 });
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
  vi.stubGlobal('getComputedStyle', (c: { computedTouchAction: string }) => ({ touchAction: c.computedTouchAction }));
});
afterEach(() => vi.unstubAllGlobals());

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
    Object.assign(size, { w: 0, h: 50 });
    const p = await make();
    h.ticks[0](0.016);
    expect(h.drawCalls).toBe(0);
    Object.assign(size, { w: 100, h: 50 });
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
    Object.assign(size, { w: 40, h: 20 });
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
const fire = (type: string, e: object = {}) =>
  h.dom.get(type)!({ type, offsetX: 0, offsetY: 0, pointerType: 'mouse', isPrimary: true, button: type === 'pointermove' ? -1 : 0, ...e });

describe('VbiePlayer pointer forwarding', () => {
  it('forwards_dom_pointers_in_backing_store_pixels', async () => {
    vi.stubGlobal('window', { devicePixelRatio: 2 });
    const p = await make();
    fire('pointermove', { offsetX: 25, offsetY: 10 }); // before the first draw: the backing store is still 0x0
    expect(pointers()).toEqual([]);
    h.ticks[0](0.016);
    fire('pointermove', { offsetX: 25, offsetY: 10 });
    expect(pointers()).toEqual([['pointer', 2, 50, 20]]);
    p.destroy();
  });

  it('sends_nothing_at_zero_size', async () => {
    const p = await make();
    h.ticks[0](0.016);
    Object.assign(size, { w: 0, h: 50 });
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

  it('a_paused_player_drops_pointers_except_leave', async () => {
    const p = await make();
    h.ticks[0](0.016);
    p.pause();
    fire('pointerdown', { offsetX: 4, offsetY: 6 });
    fire('pointermove', { offsetX: 4, offsetY: 6 });
    fire('pointerup', { offsetX: 4, offsetY: 6, pointerType: 'touch' });
    expect(pointers()).toEqual([['pointer', 3, 4, 6]]);
    p.destroy();
  });

  it('forwards_only_the_primary_pointer_and_main_button', async () => {
    const p = await make();
    h.ticks[0](0.016);
    fire('pointerdown', { button: 2 }); // right click
    fire('pointerup', { button: 2 });
    fire('pointerdown', { pointerType: 'touch', isPrimary: false }); // second finger
    fire('pointermove', { pointerType: 'touch', isPrimary: false });
    expect(pointers()).toEqual([]);
    fire('pointermove', { offsetX: 1, offsetY: 2 }); // move has button -1
    fire('pointerdown', { offsetX: 1, offsetY: 2 });
    expect(pointers()).toEqual([
      ['pointer', 2, 1, 2],
      ['pointer', 0, 1, 2],
    ]);
    p.destroy();
  });

  it('sets_touch_action_only_if_computed_auto', async () => {
    const a = canvas();
    const b = canvas({ touchAction: 'none' });
    const c = canvas({}, 'none'); // `touch-action: none` from a class or stylesheet
    const ps = await Promise.all([a, b, c].map((cv) => VbiePlayer.create({ canvas: cv, bytes: new Uint8Array([1]) })));
    expect([a.style.touchAction, b.style.touchAction, c.style.touchAction]).toEqual(['manipulation', 'none', undefined]);
    ps.forEach((p) => p.destroy());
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
  });

  it('a_listener_unsubscribed_during_delivery_is_skipped', async () => {
    const p = await make();
    const got: string[] = [];
    let off = () => {};
    p.on('event', (e) => {
      got.push(`1${e.name}`);
      off();
    });
    off = p.on('event', (e) => got.push(`2${e.name}`));
    h.events.push('[{"name":"a","payload":""},{"name":"b","payload":""}]');
    h.ticks[0](0.016);
    expect(got).toEqual(['1a', '1b']);
    p.destroy();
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

  it('a_non_finite_number_warns_once_as_such', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const p = await make();
    p.setNumber('level', NaN);
    p.setNumber('level', Infinity);
    expect(h.calls.filter((c) => c[0] === 'set_number')).toEqual([]);
    expect(warn).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledWith('vbie: setNumber("level") ignores a non-finite value (NaN)');
    p.destroy();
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

  it('text_set_get_warns_once_and_redraws_paused_player', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const p = await make();
    h.ticks[0](0.016);
    p.pause();
    const draws = h.drawCalls;
    expect(p.getText('label')).toBe('Hello');
    p.setText('label', 'Updated');
    expect(p.getText('label')).toBe('Updated');
    expect(h.drawCalls).toBe(draws + 1);
    p.setText('nope', 'ignored');
    p.setText('nope', 'ignored again');
    expect(warn).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledWith('vbie: unknown text run "nope"');
    p.destroy();
    expect(p.getText('label')).toBeUndefined();
    p.setText('label', 'after destroy');
    warn.mockRestore();
  });
});

describe('VbiePlayer speed', () => {
  it('scales_each_tick_by_speed_and_ignores_invalid_values', async () => {
    const p = await make();
    const advances = () => h.calls.filter((c) => c[0] === 'advance').map((c) => c[1]);
    expect(p.speed).toBe(1);
    h.ticks[0](0.02);
    p.speed = 0.5;
    h.ticks[0](0.02);
    p.speed = 0;
    h.ticks[0](0.02);
    for (const bad of [-1, Number.NaN, Number.POSITIVE_INFINITY, 9]) p.speed = bad;
    expect(p.speed).toBe(0);
    p.speed = 2;
    h.ticks[0](0.02);
    expect(advances()).toEqual([0.02, 0.01, 0, 0.04]);
    p.destroy();
  });
});
