import { describe, expect, it } from 'vitest';
import { advance } from '../src/app/playback';

const a = (loop: 'oneShot' | 'loop' | 'pingPong', speed = 1) => ({ duration: 1, loop, speed });

describe('advance', () => {
  it('follows_loop_mode_and_speed', () => {
    const loop = advance({ time: 0.9, dir: 1 }, 0.2, a('loop'));
    expect(loop.time).toBeCloseTo(0.1, 9);
    expect(loop.done).toBe(false);
    const ping = advance({ time: 0.9, dir: 1 }, 0.2, a('pingPong'));
    expect([ping.time, ping.dir, ping.done]).toEqual([expect.closeTo(0.9, 9), -1, false]);
    expect(advance({ time: 0.9, dir: 1 }, 0.2, a('oneShot'))).toEqual({ time: 1, dir: 1, done: true });
    expect(advance({ time: 0, dir: 1 }, 0.25, a('oneShot', 2)).time).toBeCloseTo(0.5, 9);
    expect(advance({ time: 0.3, dir: 1 }, 0.25, a('loop', 0))).toEqual({ time: 0.3, dir: 1, done: true });
  });

  it('ping_pong_folds_back_at_zero', () => {
    const back = advance({ time: 0.1, dir: -1 }, 0.3, a('pingPong'));
    expect([back.time, back.dir]).toEqual([expect.closeTo(0.2, 9), 1]);
  });
});
