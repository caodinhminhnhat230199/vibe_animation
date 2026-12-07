import { act, cleanup, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const h = vi.hoisted(() => ({ create: vi.fn() }));
vi.mock('@vbie/web', () => ({ VbiePlayer: { create: h.create } }));

import { VbiePlayer } from '../src/VbiePlayer';

let destroys: ReturnType<typeof vi.fn>[];

beforeEach(() => {
  destroys = [];
  h.create.mockReset();
  h.create.mockImplementation(async () => {
    const destroy = vi.fn();
    destroys.push(destroy);
    return { destroy };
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
});
