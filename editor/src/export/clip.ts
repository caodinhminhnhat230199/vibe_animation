import { browserHost, decode, Replayer, type Command } from '@vbie/web/render';
import { advance, type Clock } from '../app/playback';
import { EditorCore } from '../core/editor-core';
import { POINTER, type AnimationInfo } from '../core/types';
import { passSeconds, StateTour, turnSeconds } from './tour';
import { breathe } from './video';

/**
 * What plays. `animation` and `machine`: an index into `animations()` or `stateMachines()` of the artboard; an artboard
 * without either stands still. `states`: a state machine led through all its states. `animations`: every animation, in order.
 */
export interface ClipSource { kind: 'animation' | 'machine' | 'states' | 'animations'; index: number }

/** Plays a copy of a document frame by frame, apart from the one being edited. */
export class ClipPlayer {
  private replayer = new Replayer(browserHost);
  private clock: Clock = { time: 0, dir: 1 };
  /** Draw lists only define what changed, so one that was never painted leaves its definitions here. */
  private unpainted: Command[] = [];

  /** The animation that plays, and how long it has. */
  private index: number;
  private played = 0;
  private tour?: StateTour;

  private constructor(private core: EditorCore, private source: ClipSource, readonly width: number, readonly height: number) {
    this.index = source.kind === 'animations' ? 0 : source.index;
    const animation = this.animation();
    this.rewind(animation);
    if (this.isMachine) this.startMachine();
    else if (!animation && core.animations().length > 0) throw new Error('This animation is no longer in the document');
  }

  /** `source` defaults to what a player starts: the first state machine, else the first animation. */
  static async open(bytes: Uint8Array, artboard: number, source?: ClipSource): Promise<ClipPlayer> {
    const core = await EditorCore.create();
    try {
      core.open(bytes);
      const board = core.artboards()[artboard];
      if (artboard > 0 && board) core.setActiveArtboard(board.id);
      const size = core.artboard();
      if (!size || !(size.width > 0 && size.height > 0)) throw new Error('The artboard has no size');
      const plays = source ?? { kind: core.stateMachines().length > 0 ? 'machine' as const : 'animation' as const, index: 0 };
      return new ClipPlayer(core, plays, size.width, size.height);
    } catch (e) {
      core.free();
      throw e;
    }
  }

  private get isMachine() { return this.source.kind === 'machine' || this.source.kind === 'states'; }

  private animation(): AnimationInfo | undefined {
    return this.isMachine ? undefined : this.core.animations()[this.index];
  }

  /** A backward one-shot starts at its end, or nothing would move. */
  private rewind(animation: AnimationInfo | undefined): void {
    this.clock = { time: animation && animation.speed < 0 ? animation.duration : 0, dir: 1 };
  }

  private startMachine(): void {
    const machine = this.core.stateMachines()[this.source.index];
    if (!machine) throw new Error('This state machine is no longer in the document');
    if (this.source.kind === 'states') this.tour = new StateTour(this.core, machine);
    else this.core.playStart(machine.id);
  }

  /** The name of the animation that plays. */
  get playing(): string | undefined { return this.animation()?.name; }

  /**
   * How long the tour of the states takes at `fps`, at most `limit` seconds, and the states it does not show in full.
   * Runs it once unseen and starts again; the same steps then give the same tour.
   */
  async measure(fps: number, limit: number, signal?: AbortSignal): Promise<{ seconds: number; missed: string[] }> {
    const { tour } = this;
    if (!tour) throw new Error('Only a tour of the states has a length to measure');
    let pause = performance.now() + 12;
    for (let i = 0; i < Math.round(limit * fps) && !tour.done; i++) {
      tour.advance(1 / fps);
      if (performance.now() < pause) continue;
      await breathe();
      signal?.throwIfAborted();
      pause = performance.now() + 12;
    }
    if (tour.end === 0) throw new Error('No state of this state machine can play. Connect one to Entry, or choose an animation.');
    this.startMachine();
    return { seconds: Math.min(limit, tour.end), missed: tour.missed(limit) };
  }

  /** Paints the current frame over white, `width × height` pixels, once its images have decoded. */
  async draw(ctx: CanvasRenderingContext2D, width: number, height: number): Promise<void> {
    const animation = this.animation();
    const cmds = [...this.unpainted, ...decode(animation
      ? this.core.drawListAt({ animation: animation.id, time: this.clock.time })
      : this.core.drawList())];
    this.unpainted = [];
    const paint = () => {
      ctx.setTransform(width / this.width, 0, 0, height / this.height, 0, 0);
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(0, 0, this.width, this.height);
      this.replayer.replay(ctx, cmds);
    };
    paint();
    if (!cmds.some((c) => c.op === 'defineImage')) return;
    await this.replayer.imagesReady();
    // The images are held now: decoding their definitions again would start over.
    const held = cmds.filter((c) => c.op !== 'defineImage');
    cmds.splice(0, cmds.length, ...held);
    paint();
  }

  advance(dt: number): void {
    if (this.tour) return this.tour.advance(dt);
    if (this.isMachine) return void this.core.playAdvance(dt);
    let animation = this.animation();
    if (!animation) return;
    this.played += dt;
    // A hair early rather than a frame late: the steps do not add up exactly.
    const over = this.played - turnSeconds(animation);
    if (this.source.kind === 'animations' && over > -1e-6 && this.index + 1 < this.core.animations().length) {
      this.index++;
      animation = this.animation()!;
      this.rewind(animation);
      this.played = dt = Math.max(0, over);
    }
    this.clock = advance(this.clock, dt, animation);
  }

  /** A picture of a moment well into what plays, as a PNG data URL: the first frame is often still empty. */
  async still(longSide: number): Promise<string> {
    const animation = this.animation();
    this.advance(animation ? passSeconds(animation) / 2 : 1);
    const scale = longSide / Math.max(this.width, this.height);
    const canvas = document.createElement('canvas');
    Object.assign(canvas, { width: Math.max(1, Math.round(this.width * scale)), height: Math.max(1, Math.round(this.height * scale)) });
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2d canvas context unavailable');
    await this.draw(ctx, canvas.width, canvas.height);
    return canvas.toDataURL('image/png');
  }

  /** Presses and releases at a point of the artboard; only a state machine reacts. */
  tap(x: number, y: number): void {
    if (!this.isMachine) return;
    // Hit tests read the shapes of the last draw.
    this.unpainted.push(...decode(this.core.drawList()).filter((c) => ['definePath', 'updatePath', 'freePath', 'defineImage'].includes(c.op)));
    for (const kind of [POINTER.move, POINTER.down, POINTER.up]) this.core.playPointer(kind, x, y);
  }

  close(): void {
    this.replayer.clear();
    this.core.free();
  }
}
