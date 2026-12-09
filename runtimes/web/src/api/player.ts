import { ensureWasm, WasmFile, WasmInstance } from '../bridge/wasm';
import { FrameLoop } from '../player/loop';
import { decode, DecodeError, type Command } from '../render/decode';
import { browserHost } from '../render/host';
import { Replayer } from '../render/replay';

export type VbieFit = 'contain' | 'cover' | 'fill';

export interface VbiePlayerOptions {
  canvas: HTMLCanvasElement;
  src?: string;
  bytes?: Uint8Array;
  artboard?: string;
  stateMachine?: string;
  fit?: VbieFit;
}

const FIT = { contain: 0, cover: 1, fill: 2 } as const;

export class VbiePlayer {
  private replayer = new Replayer(browserHost, () => {
    this.dirty = true;
    if (!this.playing) this.render();
  });
  private loop: FrameLoop;
  private resizeObs: ResizeObserver;
  private visibleObs: IntersectionObserver;
  private lastSize = '';
  private dirty = true;
  private playing = false;
  private visible = true;
  private destroyed = false;
  private ctx: CanvasRenderingContext2D;

  private constructor(
    private canvas: HTMLCanvasElement,
    private file: WasmFile,
    private instance: WasmInstance,
    private fit: VbieFit,
  ) {
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2d canvas context unavailable');
    this.ctx = ctx;
    this.loop = new FrameLoop((dt) => this.tick(dt));
    this.resizeObs = new ResizeObserver(() => {
      this.dirty = true;
      if (!this.playing) this.render();
    });
    this.resizeObs.observe(canvas);
    this.visibleObs = new IntersectionObserver((entries) => {
      this.visible = entries.some((e) => e.isIntersecting);
      this.sync();
    });
    this.visibleObs.observe(canvas);
  }

  static async create(opts: VbiePlayerOptions): Promise<VbiePlayer> {
    await ensureWasm();
    let bytes = opts.bytes;
    if (!bytes) {
      if (!opts.src) throw new Error('VbiePlayer.create needs src or bytes');
      const res = await fetch(opts.src);
      if (!res.ok) throw new Error(`failed to fetch ${opts.src}: ${res.status}`);
      bytes = new Uint8Array(await res.arrayBuffer());
    }
    const file = WasmFile.load(bytes);
    let instance: WasmInstance;
    try {
      instance = new WasmInstance(file, opts.artboard, opts.stateMachine);
    } catch (e) {
      file.free();
      throw e;
    }
    const player = new VbiePlayer(opts.canvas, file, instance, opts.fit ?? 'contain');
    player.play();
    return player;
  }

  play(): void {
    if (this.destroyed) return;
    this.playing = true;
    this.sync();
  }

  pause(): void {
    if (this.destroyed) return;
    this.playing = false;
    this.sync();
  }

  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;
    this.loop.stop();
    this.resizeObs.disconnect();
    this.visibleObs.disconnect();
    this.replayer.clear();
    this.instance.free();
    this.file.free();
  }

  private sync(): void {
    if (this.playing && this.visible) this.loop.start();
    else this.loop.stop();
  }

  private tick(dt: number): void {
    if (this.instance.advance(dt)) this.dirty = true;
    this.render();
  }

  private render(): void {
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(this.canvas.clientWidth * dpr);
    const h = Math.round(this.canvas.clientHeight * dpr);
    if (w === 0 || h === 0) return; // keep `dirty` so DEFINE_PATH is not lost
    const size = `${w}x${h}`;
    if (size !== this.lastSize) {
      this.lastSize = size;
      this.canvas.width = w;
      this.canvas.height = h;
      this.dirty = true;
    }
    if (!this.dirty) return;
    this.dirty = false;
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.ctx.clearRect(0, 0, w, h);
    let cmds: Command[];
    try {
      cmds = decode(this.instance.draw_list(w, h, FIT[this.fit]));
    } catch (e) {
      if (!(e instanceof DecodeError)) throw e;
      cmds = e.commands; // apply the commands before the malformed one
    }
    this.replayer.replay(this.ctx, cmds);
  }
}
