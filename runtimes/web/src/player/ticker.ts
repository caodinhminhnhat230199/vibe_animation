type Sub = { tick: (dtSeconds: number) => void; last: number | undefined };

/** One requestAnimationFrame loop for every subscriber; dt per subscriber starts at 0, clamped to [0, 0.1] s. */
export class Ticker {
  private subs = new Set<Sub>();
  private handle: number | undefined;

  constructor(
    private raf: (cb: (t: number) => void) => number = (cb) => requestAnimationFrame(cb),
    private caf: (h: number) => void = (h) => cancelAnimationFrame(h),
  ) {}

  /** Returns remove(); first add starts rAF, last remove cancels it. */
  add(tick: (dtSeconds: number) => void): () => void {
    const sub: Sub = { tick, last: undefined };
    this.subs.add(sub);
    this.handle ??= this.raf(this.frame);
    return () => {
      if (!this.subs.delete(sub) || this.subs.size > 0 || this.handle === undefined) return;
      this.caf(this.handle);
      this.handle = undefined;
    };
  }

  private frame = (t: number): void => {
    this.handle = this.raf(this.frame);
    // snapshot: add/remove inside a tick is safe; a subscriber added now first runs next frame
    for (const s of [...this.subs]) {
      const dt = s.last === undefined ? 0 : Math.min(Math.max((t - s.last) / 1000, 0), 0.1);
      s.last = t;
      try {
        s.tick(dt);
      } catch (e) {
        queueMicrotask(() => {
          throw e; // report without starving the other subscribers
        });
      }
    }
  };
}

export const sharedTicker = new Ticker();
