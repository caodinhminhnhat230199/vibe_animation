import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({ create: vi.fn() }));
vi.mock('@vbie/web', () => ({ VbiePlayer: { create: h.create } }));

import { createRef } from 'react';
import { VbiePlayer, type VbieHandle } from '../src/VbiePlayer';
import { fakePlayer, type FakePlayer } from './fake-player';

let players: FakePlayer[];
let destroys: ReturnType<typeof vi.fn>[];

beforeEach(() => {
  players = [];
  destroys = [];
  h.create.mockReset();
  h.create.mockImplementation(async () => {
    const p = fakePlayer();
    players.push(p);
    destroys.push(p.destroy);
    return p;
  });
});
afterEach(cleanup);

const flush = () => act(async () => {});

describe('VbiePlayer', () => {
  it('creates_once_and_destroys_on_unmount', async () => {
    const { unmount } = render(<VbiePlayer src="a.json" />);
    await flush();
    expect(h.create).toHaveBeenCalledTimes(1);
    expect(h.create.mock.calls[0][0]).toMatchObject({ src: 'a.json' });
    expect(destroys[0]).not.toHaveBeenCalled();
    unmount();
    expect(destroys[0]).toHaveBeenCalledTimes(1);
  });

  it('recreates_when_src_changes', async () => {
    const { rerender } = render(<VbiePlayer src="a.json" />);
    await flush();
    rerender(<VbiePlayer src="b.json" />);
    await flush();
    expect(h.create).toHaveBeenCalledTimes(2);
    expect(destroys[0]).toHaveBeenCalledTimes(1);
    expect(destroys[1]).not.toHaveBeenCalled();
  });

  it('destroy_if_unmounted_before_create_resolves', async () => {
    let resolve!: (p: { destroy: () => void }) => void;
    const destroy = vi.fn();
    h.create.mockImplementation(() => new Promise((r) => (resolve = r)));
    const { unmount } = render(<VbiePlayer src="a.json" />);
    unmount();
    await act(async () => resolve({ destroy }));
    expect(destroy).toHaveBeenCalledTimes(1);
  });

  it('on_event_prop_receives_player_events', async () => {
    const onEvent = vi.fn();
    render(<VbiePlayer src="a.json" onEvent={onEvent} />);
    await flush();
    players[0].emit({ name: 'a', payload: '' });
    expect(onEvent).toHaveBeenCalledWith({ name: 'a', payload: '' });
  });

  it('changing_on_event_keeps_the_player', async () => {
    const first = vi.fn();
    const second = vi.fn();
    const { rerender } = render(<VbiePlayer src="a.json" onEvent={first} />);
    await flush();
    rerender(<VbiePlayer src="a.json" onEvent={second} />);
    await flush();
    players[0].emit({ name: 'b', payload: 'x' });
    expect(h.create).toHaveBeenCalledTimes(1);
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledWith({ name: 'b', payload: 'x' });
  });

  it('to_blob_is_undefined_until_the_player_loads', async () => {
    const ref = createRef<VbieHandle>();
    render(<VbiePlayer src="a.json" ref={ref} />);
    expect(ref.current!.toBlob(3, 4)).toBeUndefined();
    await flush();
    expect((await ref.current!.toBlob(3, 4))!.size).toBe(3);
  });

  it('canvas_props_pass_through', async () => {
    const onClick = vi.fn();
    const { container } = render(<VbiePlayer src="a.json" onClick={onClick} aria-label="Like button" />);
    await flush();
    const canvas = container.querySelector('canvas')!;
    fireEvent.click(canvas);
    expect(onClick).toHaveBeenCalledTimes(1);
    expect(canvas.getAttribute('aria-label')).toBe('Like button');
  });

  it('applies_speed_on_create_and_when_the_prop_changes_without_recreating', async () => {
    const { rerender } = render(<VbiePlayer src="a.json" speed={0.5} />);
    await flush();
    expect(players[0].speed).toBe(0.5);
    rerender(<VbiePlayer src="a.json" speed={1} />);
    expect(players[0].speed).toBe(1);
    rerender(<VbiePlayer src="a.json" />);
    expect(players[0].speed).toBe(1);
    expect(h.create).toHaveBeenCalledTimes(1);
  });
});

