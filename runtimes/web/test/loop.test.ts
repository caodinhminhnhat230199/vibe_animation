import { describe, expect, it } from 'vitest';
import { FrameLoop } from '../src/player/loop';

describe('FrameLoop', () => {
  it('clamps dt, starts at zero, and stops', () => {
    let cb: ((t: number) => void) | undefined;
    const raf = (f: (t: number) => void) => {
      cb = f;
      return 1;
    };
    const caf = () => {
      cb = undefined;
    };
    const dts: number[] = [];
    const loop = new FrameLoop((dt) => dts.push(dt), raf, caf);
    loop.start();
    cb?.(1000);
    cb?.(1016);
    cb?.(3016);
    expect(dts[0]).toBe(0);
    expect(dts[1]).toBeCloseTo(0.016);
    expect(dts[2]).toBe(0.1);
    loop.stop();
    expect(cb).toBeUndefined();
    expect(dts).toHaveLength(3);
  });
});
