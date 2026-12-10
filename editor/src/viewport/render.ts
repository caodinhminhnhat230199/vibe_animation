import type { Command, Replayer } from '@vbie/web/render';
import type { Camera } from '../store/ui';

export interface Frame {
  width: number; // CSS px
  height: number;
  dpr: number;
  camera: Camera;
  artboard: { width: number; height: number } | null;
  cmds: Command[];
  replayer: Pick<Replayer, 'replay'>;
  overlay?: (ctx: CanvasRenderingContext2D) => void; // screen space, CSS px
}

/** Paints the canvas, the artboard clipped to its rect with the core draw list (artboard units), then the overlay. */
export function renderFrame(ctx: CanvasRenderingContext2D, f: Frame): void {
  const { dpr, camera: c } = f;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = '#1e1e1e';
  ctx.fillRect(0, 0, f.width * dpr, f.height * dpr);
  if (f.artboard) {
    const { width: aw, height: ah } = f.artboard;
    ctx.setTransform(dpr * c.zoom, 0, 0, dpr * c.zoom, dpr * c.x, dpr * c.y);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, aw, ah);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, aw, ah);
    ctx.clip();
    f.replayer.replay(ctx, f.cmds);
    ctx.restore();
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  f.overlay?.(ctx);
}
