/** requestAnimationFrame loop that hands `tick` a clamped delta in seconds. */
export class FrameLoop {
  private handle: number | undefined;
  private last: number | undefined;

  constructor(
    private tick: (dtSeconds: number) => void,
    private raf: (cb: (t: number) => void) => number = (cb) => requestAnimationFrame(cb),
    private caf: (h: number) => void = (h) => cancelAnimationFrame(h),
  ) {}

  start(): void {
    if (this.handle !== undefined) return;
    this.last = undefined;
    const frame = (t: number) => {
      const dt = this.last === undefined ? 0 : Math.min(Math.max((t - this.last) / 1000, 0), 0.1);
      this.last = t;
      this.handle = this.raf(frame);
      this.tick(dt);
    };
    this.handle = this.raf(frame);
  }

  stop(): void {
    if (this.handle !== undefined) this.caf(this.handle);
    this.handle = undefined;
  }
}
