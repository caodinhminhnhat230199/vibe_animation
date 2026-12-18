import type { Command, Replayer } from '@vbie/web/render';
import type { Camera } from '../store/ui';
import type { OnionGhostLayer } from './onion_skin';

export interface Frame {
  width: number; // CSS px
  height: number;
  dpr: number;
  camera: Camera;
  artboard: { width: number; height: number } | null;
  cmds: Command[];
  replayer: Pick<Replayer, 'replay'>;
  onionSkins?: readonly OnionGhostLayer[];
  referenceImage?: { image: HTMLImageElement; opacity: number } | null;
  overlay?: (ctx: CanvasRenderingContext2D) => void; // screen space, CSS px
}

/** Paints the canvas, the artboard clipped to its rect with optional onion skins and draw list, then the overlay. */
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
    if (f.onionSkins && f.onionSkins.length > 0) {
      for (const ghost of f.onionSkins) {
        ctx.save();
        ctx.globalAlpha = ghost.alpha;
        ctx.drawImage(ghost.canvas, 0, 0, aw, ah);
        ctx.restore();
      }
    }
    f.replayer.replay(ctx, f.cmds);
    if (f.referenceImage && f.referenceImage.image.naturalWidth > 0 && f.referenceImage.opacity > 0) {
      const img = f.referenceImage.image;
      const scale = Math.min(aw / img.naturalWidth, ah / img.naturalHeight);
      const rw = img.naturalWidth * scale;
      const rh = img.naturalHeight * scale;
      ctx.save();
      ctx.globalAlpha = Math.max(0, Math.min(1, f.referenceImage.opacity));
      ctx.drawImage(img, (aw - rw) / 2, (ah - rh) / 2, rw, rh);
      ctx.restore();
    }
    ctx.restore();
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  f.overlay?.(ctx);
}
