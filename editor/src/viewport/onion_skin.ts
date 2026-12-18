import { browserHost, decode, DecodeError, Replayer, type Command } from '@vbie/web/render';

export interface OnionGhostSpec {
  offset: number;
  time: number;
  tint: string;
  alpha: number;
}

export interface OnionGhostLayer {
  canvas: HTMLCanvasElement;
  alpha: number;
}

const DEFAULT_OFFSETS = [-2, -1, 1, 2];
const PAST_TINT = '#3b82f6';
const FUTURE_TINT = '#22c55e';
const MAX_GHOST_CACHE = 16;

function decodeSafe(bytes: Uint8Array): Command[] {
  try {
    return decode(bytes);
  } catch (e) {
    if (e instanceof DecodeError) return e.commands;
    throw e;
  }
}

/**
 * Computes valid ghost frame timestamps and blue (past) / green (future) tints around `time`.
 */
export function onionFrameTimes(
  time: number,
  duration: number,
  offsets: readonly number[] = DEFAULT_OFFSETS,
  fps = 60,
): OnionGhostSpec[] {
  if (!(duration > 0) || !Number.isFinite(time)) return [];
  const out: OnionGhostSpec[] = [];
  const seen = new Set<number>();
  for (const offset of offsets) {
    if (offset === 0) continue;
    const t = Math.min(duration, Math.max(0, time + offset / fps));
    const rounded = Math.round(t * 10000);
    if (Math.abs(t - time) <= 1e-4 || seen.has(rounded)) continue;
    seen.add(rounded);
    out.push({
      offset,
      time: t,
      tint: offset < 0 ? PAST_TINT : FUTURE_TINT,
      alpha: 0.28 / Math.abs(offset),
    });
  }
  return out;
}

/**
 * Renders and LRU-caches tinted `-2/-1/+1/+2` ghost bitmaps for Animate-mode Onion Skinning.
 */
export class OnionSkinRenderer {
  private replayer: Replayer | null = null;
  private readonly cache = new Map<string, HTMLCanvasElement>();

  collectGhosts(input: {
    docRevision: number;
    animationId: number;
    time: number;
    duration: number;
    artboardWidth: number;
    artboardHeight: number;
    invalidateDraw: () => void;
    drawListAt: (pose: { animation: number; time: number }) => Uint8Array;
  }): OnionGhostLayer[] {
    const aw = Math.max(1, Math.round(input.artboardWidth));
    const ah = Math.max(1, Math.round(input.artboardHeight));
    const specs = onionFrameTimes(input.time, input.duration);
    if (specs.length === 0) return [];

    const out: OnionGhostLayer[] = [];
    let renderedAny = false;
    for (const spec of specs) {
      const key = `${input.docRevision}:${input.animationId}:${spec.time.toFixed(4)}:${aw}x${ah}`;
      let canvas = this.cache.get(key);
      if (canvas) {
        this.cache.delete(key);
        this.cache.set(key, canvas);
      } else {
        renderedAny = true;
        input.invalidateDraw();
        const cmds = decodeSafe(input.drawListAt({ animation: input.animationId, time: spec.time }));
        canvas = document.createElement('canvas');
        canvas.width = aw;
        canvas.height = ah;
        const gctx = canvas.getContext('2d');
        if (gctx) {
          this.replayer ??= new Replayer(browserHost);
          this.replayer.replay(gctx, cmds);
          gctx.save();
          gctx.globalCompositeOperation = 'source-atop';
          gctx.fillStyle = spec.tint;
          gctx.globalAlpha = 0.65;
          gctx.fillRect(0, 0, aw, ah);
          gctx.restore();
        }
        this.cache.set(key, canvas);
        while (this.cache.size > MAX_GHOST_CACHE) {
          const oldest = this.cache.keys().next().value;
          if (!oldest) break;
          const oldCanvas = this.cache.get(oldest);
          if (oldCanvas) {
            oldCanvas.width = 0;
            oldCanvas.height = 0;
          }
          this.cache.delete(oldest);
        }
      }
      out.push({ canvas, alpha: spec.alpha });
    }
    if (renderedAny) {
      // Restore full path definitions on the main viewport replayer next frame.
      input.invalidateDraw();
    }
    return out;
  }

  clear(): void {
    for (const c of this.cache.values()) {
      c.width = 0;
      c.height = 0;
    }
    this.cache.clear();
    this.replayer?.clear();
  }
}
