/** The largest picture file read; the core stores at most MAX_BYTES and MAX_PIXELS of it. */
export const MAX_IMAGE_FILE_BYTES = 64 * 1024 * 1024;
export const IMAGE_TOO_BIG = 'the picture is over 64 MiB';
const MAX_BYTES = 4 * 1024 * 1024;
const MAX_PIXELS = 4 * 1024 * 1024;

export const isImage = (f: { name: string; type: string }) => /\.(png|jpe?g)$/i.test(f.name) || /^image\/(png|jpeg)$/.test(f.type);

/** The next width and height to try: within MAX_PIXELS, then smaller each round until the file fits. */
export function fitSize(width: number, height: number, round: number): [number, number] {
  const scale = Math.min(1, Math.sqrt(MAX_PIXELS / (width * height))) * 0.7 ** round;
  return [Math.max(1, Math.floor(width * scale)), Math.max(1, Math.floor(height * scale))];
}

/**
 * The picture as bytes the core takes. A small PNG stays as it is; a larger one is scaled down. A JPEG is always
 * written again: its rotation flag is applied (not every runtime reads it) and its metadata, such as the place it was
 * taken, stays out of the shared file.
 */
export async function imageBytes(file: Blob): Promise<Uint8Array> {
  const source = new Uint8Array(await file.arrayBuffer());
  const png = source[0] === 0x89 && source[1] === 0x50;
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(new Blob([source], { type: png ? 'image/png' : 'image/jpeg' }));
  } catch {
    throw new Error('the picture could not be read');
  }
  try {
    const { width, height } = bitmap;
    if (png && source.length <= MAX_BYTES && width * height <= MAX_PIXELS) return source;
    for (let round = 0; ; round++) {
      const [w, h] = fitSize(width, height, round);
      const canvas = document.createElement('canvas');
      [canvas.width, canvas.height] = [w, h];
      const ctx = canvas.getContext('2d');
      if (!ctx) throw new Error('the picture could not be read');
      ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(bitmap, 0, 0, w, h);
      const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, png ? 'image/png' : 'image/jpeg', 0.92));
      if (!blob) throw new Error('the picture could not be read');
      if (blob.size <= MAX_BYTES || (w === 1 && h === 1)) return new Uint8Array(await blob.arrayBuffer());
    }
  } finally {
    bitmap.close();
  }
}
