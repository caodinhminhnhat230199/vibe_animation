import type { ReplayHost } from './replay';

/** Browser host: layers on `OffscreenCanvas`, images through `createImageBitmap`. */
export const browserHost: ReplayHost = {
  gpuEffects: true,
  createLayer(width, height) {
    const ctx = new OffscreenCanvas(width, height).getContext('2d');
    if (!ctx) throw new Error('2d context unavailable');
    return ctx;
  },
  // `decode` copies image bytes into a fresh ArrayBuffer (never shared memory).
  decodeImage: (bytes, mime) =>
    // No colour-space conversion (gAMA / iCCP), like the reference renderer.
    createImageBitmap(new Blob([bytes as Uint8Array<ArrayBuffer>], { type: `image/${mime}` }), {
      colorSpaceConversion: 'none',
    }),
};
