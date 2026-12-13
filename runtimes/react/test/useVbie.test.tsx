import { act, cleanup, render } from '@testing-library/react';
import { useEffect } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({ create: vi.fn() }));
vi.mock('@vbie/web', () => ({ VbiePlayer: { create: h.create } }));

import { useVbie } from '../src/useVbie';
import { VbiePlayer } from '../src/VbiePlayer';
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
});
