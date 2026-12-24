import { drawListView, ensureWasm, WasmFile, WasmInstance } from '../bridge/wasm';
import { sharedTicker } from '../player/ticker';
import { decode, DecodeError, type Command } from '../render/decode';
import { browserHost } from '../render/host';
import { Replayer } from '../render/replay';
import { POINTER_KIND, pointerKinds, type VbiePointerKind } from './pointer';
import { VbieViewModel } from './viewmodel';

export type VbieFit = 'contain' | 'cover' | 'fill' | 'layout';

export interface VbiePlayerOptions {
  canvas: HTMLCanvasElement;
  src?: string;
  bytes?: Uint8Array;
  artboard?: string;
  stateMachine?: string;
  fit?: VbieFit;
}

export interface VbieEvent {
  name: string;
  payload: string;
}

export type VbieInput =
  | { name: string; type: 'bool'; value: boolean }
  | { name: string; type: 'number'; value: number }
  | { name: string; type: 'trigger' };

const FIT = { contain: 0, cover: 1, fill: 2, layout: 3 } as const;
const POINTER_EVENTS = ['pointerdown', 'pointerup', 'pointermove', 'pointerleave', 'pointercancel'] as const;

/** Longest side `toBlob` accepts, in pixels. */
export const MAX_SNAPSHOT_SIDE = 8192;

/** Fastest playback rate a player accepts. */
export const MAX_SPEED = 8;

export class VbiePlayer {
  private replayer = new Replayer(browserHost, () => {
    this.dirty = true;
    if (!this.playing) this.render();
  });
  private remove: (() => void) | undefined;
  private resizeObs: ResizeObserver;
  private visibleObs: IntersectionObserver;
  private lastSize = '';
  /** CSS size, read from layout only at start and on resize (never per frame). */
  private cssWidth = 0;
  private cssHeight = 0;
  private dirty = true;
  private playing = false;
  private playbackSpeed = 1;
  private visible = true;
  private destroyed = false;
  private ctx: CanvasRenderingContext2D;
  private listeners = new Set<(e: VbieEvent) => void>();
  private warned = new Set<string>();
  private onPointer = (e: PointerEvent) => {
    if (!e.isPrimary || e.button > 0) return; // second finger, right/middle click (move has button -1)
    // offsetX/Y are CSS pixels; the core expects the backing-store pixels of the last draw.
    if (this.cssWidth === 0 || this.cssHeight === 0 || this.canvas.width === 0 || this.canvas.height === 0) return;
    const x = (e.offsetX * this.canvas.width) / this.cssWidth;
    const y = (e.offsetY * this.canvas.height) / this.cssHeight;
    for (const k of pointerKinds(e.type, e.pointerType)) {
      if (!this.playing && k !== 'leave') continue; // a paused player only lets hover end
      this.pointer(k, x, y);
    }
  };

  private constructor(
    private canvas: HTMLCanvasElement,
    private file: WasmFile,
    private instance: WasmInstance,
    private fit: VbieFit,
  ) {
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2d canvas context unavailable');
    this.ctx = ctx;
    this.measure();
    this.resizeObs = new ResizeObserver(() => {
      this.measure();
      this.dirty = true;
      if (!this.playing) this.render();
    });
    this.resizeObs.observe(canvas);
    this.visibleObs = new IntersectionObserver((entries) => {
      this.visible = entries.some((e) => e.isIntersecting);
      this.sync();
    });
    this.visibleObs.observe(canvas);
    // No double-tap zoom delay. Only when nothing (inline style, class, stylesheet) set it: an inline
    // default would override a consumer's `touch-action: none` rule for drags.
    if (getComputedStyle(canvas).touchAction === 'auto') canvas.style.touchAction = 'manipulation';
    for (const t of POINTER_EVENTS) canvas.addEventListener(t, this.onPointer);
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
    this.stopLoop();
    this.resizeObs.disconnect();
    this.visibleObs.disconnect();
    for (const t of POINTER_EVENTS) this.canvas.removeEventListener(t, this.onPointer);
    this.listeners.clear();
    this.replayer.clear();
    this.instance.free();
    this.file.free();
  }

  /** Back to the initial state (inputs to defaults, layers to Entry); a paused player redraws at once. */
  reset(): void {
    if (this.destroyed) return;
    this.instance.reset();
    this.dirty = true;
    if (!this.playing) this.render();
  }

  setBool(name: string, value: boolean): void {
    if (!this.destroyed) this.known(name, this.instance.set_bool(name, value));
  }

  setNumber(name: string, value: number): void {
    if (this.destroyed) return;
    if (Number.isFinite(value)) this.known(name, this.instance.set_number(name, value));
    else this.warnOnce(`\0nonfinite ${name}`, `vbie: setNumber("${name}") ignores a non-finite value (${value})`);
  }

  fireTrigger(name: string): void {
    if (!this.destroyed) this.known(name, this.instance.fire_trigger(name));
  }

  getBool(name: string): boolean | undefined {
    return this.destroyed ? undefined : this.instance.get_bool(name);
  }

  getNumber(name: string): number | undefined {
    return this.destroyed ? undefined : this.instance.get_number(name);
  }

  inputs(): VbieInput[] {
    return this.destroyed ? [] : (JSON.parse(this.instance.inputs()) as VbieInput[]);
  }

  /** Updates every text run named `name` and marks a paused player dirty. */
  setText(name: string, value: string): void {
    if (this.destroyed) return;
    if (this.instance.set_text(name, value)) {
      this.dirty = true;
      if (!this.playing) this.render();
    } else {
      this.warnOnce(`\0text ${name}`, `vbie: unknown text run "${name}"`);
    }
  }

  /** Returns the current string of text run `name`, or undefined if unknown or destroyed. */
  getText(name: string): string | undefined {
    return this.destroyed ? undefined : this.instance.get_text(name);
  }

  /** Queues a pointer event in canvas backing-store pixels (the view of the last draw). */
  pointer(kind: VbiePointerKind, x: number, y: number): void {
    if (!this.destroyed && Object.hasOwn(POINTER_KIND, kind)) this.instance.pointer(POINTER_KIND[kind], x, y);
  }

  /** Delivers a keyboard event (`keyCode`, `down`) to active `KeyboardListener`s. */
  key(keyCode: string, down: boolean): void {
    if (!this.destroyed) this.instance.key(keyCode, down);
  }

  /** ViewModel handle for bound properties (`number`, `boolean`, `string`, `color`, `trigger`, `enumKind`). */
  viewModel(): VbieViewModel {
    return new VbieViewModel(
      this.instance,
      () => this.destroyed,
      () => {
        this.dirty = true;
        if (!this.playing) this.render();
      },
      (k, msg) => this.warnOnce(k, msg),
    );
  }

  /**
   * The current pose as a PNG of `width` × `height` pixels, once its images have decoded. The canvas may be
   * detached: to share a card, create a player on `document.createElement('canvas')` with that artboard.
   */
  async toBlob(width: number, height: number): Promise<Blob> {
    if (![width, height].every((v) => Number.isInteger(v) && v > 0 && v <= MAX_SNAPSHOT_SIDE))
      throw new RangeError(`vbie: toBlob needs whole sides within 1..${MAX_SNAPSHOT_SIDE}`);
    const canvas = document.createElement('canvas');
    Object.assign(canvas, { width, height });
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2d canvas context unavailable');
    const draw = () => {
      if (this.destroyed) throw new Error('vbie: the player is destroyed');
      this.drawInto(ctx, width, height);
      // Pointers map through the view of the last draw, so put the on-screen one back.
      this.dirty = true;
      this.render();
      // Off screen no later frame would shrink the layers the snapshot made.
      if (this.cssWidth === 0 || this.cssHeight === 0) this.replayer.releaseLayers();
    };
    draw(); // sends the image definitions
    await this.replayer.imagesReady();
    draw();
    return new Promise((resolve, reject) => {
      canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('vbie: could not encode the snapshot'))), 'image/png');
    });
  }

  /** Subscribes to state machine events, delivered once per frame after the draw. Returns unsubscribe. */
  on(type: 'event', listener: (e: VbieEvent) => void): () => void {
    if (type !== 'event' || this.destroyed) return () => {};
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private known(name: string, ok: boolean): void {
    if (!ok) this.warnOnce(name, `vbie: unknown input "${name}"`);
  }

  private warnOnce(key: string, message: string): void {
    if (this.warned.has(key)) return;
    this.warned.add(key);
    console.warn(message);
  }

  private sync(): void {
    if (this.playing && this.visible) this.remove ??= sharedTicker.add((dt) => this.tick(dt));
    else this.stopLoop();
  }

  private stopLoop(): void {
    this.remove?.();
    this.remove = undefined;
  }

  /** Playback rate, 0..=8 (0 holds the pose, 0.5 is half speed); default 1. Other values are ignored with a warning. */
  get speed(): number {
    return this.playbackSpeed;
  }

  set speed(value: number) {
    if (!Number.isFinite(value) || value < 0 || value > MAX_SPEED) {
      this.warnOnce('\0speed', `vbie: speed must be within 0..${MAX_SPEED}; ignored ${value}`);
      return;
    }
    this.playbackSpeed = value;
  }

  private tick(dt: number): void {
    if (this.destroyed) return; // destroyed by an earlier subscriber in the same frame
    if (this.instance.advance(dt * this.playbackSpeed)) this.dirty = true;
    this.render();
    this.deliver(this.instance.events()); // drained every frame so the core queue never fills
  }

  private deliver(json: string): void {
    if (json === '[]') return;
    for (const e of JSON.parse(json) as VbieEvent[]) {
      for (const listener of [...this.listeners]) {
        if (this.destroyed) return; // a listener destroyed this player
        if (!this.listeners.has(listener)) continue; // unsubscribed earlier in this delivery
        try {
          listener(e);
        } catch (err) {
          queueMicrotask(() => {
            throw err;
          });
        }
      }
    }
  }

  private measure(): void {
    this.cssWidth = this.canvas.clientWidth;
    this.cssHeight = this.canvas.clientHeight;
  }

  private render(): void {
    // devicePixelRatio is no layout read, so a DPR-only change (another screen) applies at once.
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(this.cssWidth * dpr);
    const h = Math.round(this.cssHeight * dpr);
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
    this.drawInto(this.ctx, w, h);
  }

  private drawInto(ctx: CanvasRenderingContext2D, w: number, h: number): void {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    let cmds: Command[];
    try {
      cmds = decode(drawListView(this.instance, w, h, FIT[this.fit]));
    } catch (e) {
      if (!(e instanceof DecodeError)) throw e;
      cmds = e.commands; // apply the commands before the malformed one
    }
    this.replayer.replay(ctx, cmds);
  }
}
