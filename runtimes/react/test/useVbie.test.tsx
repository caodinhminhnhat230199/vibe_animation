import { act, cleanup, render } from '@testing-library/react';
import { StrictMode, useEffect } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({ create: vi.fn() }));
vi.mock('@vbie/web', () => ({ VbiePlayer: { create: h.create } }));

import { useVbie } from '../src/useVbie';
import { VbiePlayer, type VbieHandle } from '../src/VbiePlayer';
import { fakePlayer, type FakePlayer } from './fake-player';

let players: FakePlayer[];
let api: ReturnType<typeof useVbie>;

beforeEach(() => {
  players = [];
  h.create.mockReset();
  h.create.mockImplementation(async () => {
    players.push(fakePlayer());
    return players.at(-1);
  });
});
afterEach(cleanup);

const flush = () => act(async () => {});

/** Resolves the next `create` only when the test calls the returned function. */
function deferCreate() {
  let resolve!: (p: FakePlayer) => void;
  h.create.mockImplementationOnce(() => new Promise((r) => (resolve = r)));
  return (p: FakePlayer) => act(async () => resolve(p));
}

function App({ src = 'a.json', onMount }: { src?: string; onMount?: (vbie: ReturnType<typeof useVbie>) => void }) {
  const vbie = useVbie();
  api = vbie;
  useEffect(() => onMount?.(vbie), []); // mount only
  return <VbiePlayer ref={vbie.ref} src={src} />;
}

describe('useVbie', () => {
  it('use_vbie_drives_the_player', async () => {
    const { rerender } = render(<App />);
    await flush();
    const first = api;
    rerender(<App />);
    expect(api).toBe(first); // stable across renders
    api.fireTrigger('success');
    api.setBool('hover', true);
    expect(players[0].calls).toEqual([
      ['fireTrigger', 'success'],
      ['setBool', 'hover', true],
    ]);
    expect(api.getBool('hover')).toBe(true);
    expect(api.inputs()).toEqual([{ name: 'hover', type: 'bool', value: true }]);
  });

  it('calls_before_load_are_queued', async () => {
    const resolve = deferCreate();
    render(<App onMount={(vbie) => (vbie.setBool('hover', true), vbie.fireTrigger('go'))} />);
    expect(api.getBool('hover')).toBeUndefined();
    expect(api.inputs()).toEqual([]);
    const p = fakePlayer();
    await resolve(p);
    expect(p.calls).toEqual([
      ['setBool', 'hover', true],
      ['fireTrigger', 'go'],
    ]);
  });

  it('queued_sets_collapse_by_name_and_a_reset_drops_earlier_inputs', async () => {
    const resolve = deferCreate();
    render(
      <App
        onMount={(vbie) => {
          vbie.fireTrigger('lost'); // dropped by the reset below
          vbie.setBool('hover', true);
          vbie.pause(); // play state is not an input: survives the reset
          vbie.reset();
          vbie.setNumber('level', 1);
          vbie.setBool('hover', true);
          vbie.fireTrigger('go');
          vbie.setNumber('level', 2); // keeps the place of the first `level`
          vbie.setBool('level', false); // another kind: its own entry
          vbie.setBool('hover', false);
        }}
      />,
    );
    const p = fakePlayer();
    await resolve(p);
    expect(p.calls).toEqual([
      ['pause'],
      ['reset'],
      ['setNumber', 'level', 2],
      ['setBool', 'hover', false],
      ['fireTrigger', 'go'],
      ['setBool', 'level', false],
    ]);
  });

  it('a_new_src_drops_the_queue', async () => {
    const resolve = deferCreate();
    const { rerender } = render(<App src="a.json" />);
    api.setBool('hover', true);
    rerender(<App src="b.json" />);
    await flush();
    const old = fakePlayer();
    await resolve(old);
    expect(old.destroy).toHaveBeenCalledTimes(1);
    expect(old.calls).toEqual([]);
    expect(players[0].calls).toEqual([]);
    api.fireTrigger('go'); // the new player is live
    expect(players[0].calls).toEqual([['fireTrigger', 'go']]);
  });

  it('strict_mode_delivers_a_mount_call_once', async () => {
    render(
      <StrictMode>
        <App onMount={(vbie) => vbie.setBool('hover', true)} />
      </StrictMode>,
    );
    await flush();
    expect(h.create).toHaveBeenCalledTimes(2); // the first player is destroyed by the strict re-run
    expect(players[0].destroy).toHaveBeenCalledTimes(1);
    expect(players.flatMap((p) => p.calls)).toEqual([['setBool', 'hover', true]]);
  });

  it('a_call_after_unmount_does_nothing', async () => {
    const resolve = deferCreate();
    let handle!: VbieHandle;
    const { unmount } = render(<VbiePlayer ref={(h) => void (h && (handle = h))} src="a.json" />);
    unmount();
    handle.setBool('hover', true); // a handle kept past unmount
    const p = fakePlayer();
    await resolve(p);
    expect(p.destroy).toHaveBeenCalledTimes(1);
    expect(p.calls).toEqual([]);
    expect(handle.getBool('hover')).toBeUndefined();
  });

  it('getters_are_undefined_after_a_src_change', async () => {
    const { rerender } = render(<App src="a.json" />);
    await flush();
    expect(api.getBool('hover')).toBe(true);
    deferCreate();
    rerender(<App src="b.json" />);
    await flush();
    expect(api.getBool('hover')).toBeUndefined();
    expect(api.getNumber('x')).toBeUndefined();
    expect(api.getText('label')).toBeUndefined();
    expect(api.inputs()).toEqual([]);
  });

  it('text_calls_queue_before_load_and_respect_reset', async () => {
    const resolve = deferCreate();
    render(
      <App
        onMount={(vbie) => {
          vbie.setText('label', 'dropped');
          vbie.reset();
          vbie.setText('label', 'first');
          vbie.setText('label', 'latest');
        }}
      />,
    );
    expect(api.getText('label')).toBeUndefined();
    const p = fakePlayer();
    await resolve(p);
    expect(p.calls).toEqual([
      ['reset'],
      ['setText', 'label', 'latest'],
    ]);
    expect(api.getText('label')).toBe('Hello');
  });
  it('queues ViewModel writes and triggers on a stable handle before load', async () => {
    const resolve = deferCreate();
    render(<App />);
    const model = api.viewModel()!;
    expect(model.properties()).toEqual([]);
    expect(model.getNumber('count')).toBeUndefined();
    model.setBool('ready', false);
    model.fireTrigger('discarded');
    api.reset();
    model.setNumber('count', 1);
    model.fireTrigger('go');
    model.setNumber('count', 2);
    model.setNumber('count', Number.NaN);
    model.setBool('count', true);
    model.setString('title', 'VBIE');
    model.setColor('ink', 0xff123456);
    model.fireTrigger('go');
    const p = fakePlayer();
    await resolve(p);
    expect(api.viewModel()).toBe(model);
    expect(model.getNumber('count')).toBe(0.5);
    model.setNumber('count', 3);
    expect(p.calls).toEqual([
      ['reset'],
      ['vm.setNumber', 'count', 2],
      ['vm.fireTrigger', 'go'],
      ['vm.setBool', 'count', true],
      ['vm.setString', 'title', 'VBIE'],
      ['vm.setColor', 'ink', 0xff123456],
      ['vm.fireTrigger', 'go'],
      ['vm.setNumber', 'count', 3],
    ]);
  });

  it('detaches a held ViewModel on reload and unmount', async () => {
    const initial = deferCreate();
    const { rerender, unmount } = render(<App src="a.json" />);
    const model = api.viewModel()!;
    expect(model).toBeDefined();
    model.setBool('stale', true);
    const reload = deferCreate();
    rerender(<App src="b.json" />);
    const stale = fakePlayer();
    await initial(stale);
    expect(stale.calls).toEqual([]);
    expect(stale.destroy).toHaveBeenCalledTimes(1);
    model.setBool('fresh', true);
    const live = fakePlayer();
    await reload(live);
    expect(live.calls).toEqual([['vm.setBool', 'fresh', true]]);
    unmount();
    expect(model.getNumber('count')).toBeUndefined();
    model.fireTrigger('dropped');
    expect(live.calls).toEqual([['vm.setBool', 'fresh', true]]);
  });

});
