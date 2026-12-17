import { deflateSync, inflateSync } from 'node:zlib';

const SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const MAX_BASE64 = 8 * 1024 * 1024;
const MAX_PIXELS = 1024 * 1024;

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) {
      crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

interface Decoded { width: number; height: number; pixels: Buffer }

function paeth(left: number, up: number, upperLeft: number): number {
  const guess = left + up - upperLeft;
  const a = Math.abs(guess - left);
  const b = Math.abs(guess - up);
  const c = Math.abs(guess - upperLeft);
  return a <= b && a <= c ? left : b <= c ? up : upperLeft;
}

/** Decode only bounded RGBA8 PNGs emitted by vbie-raster. */
function decodePng(base64: unknown): Decoded | null {
  if (typeof base64 !== 'string' || base64.length > MAX_BASE64 || base64.length % 4 !== 0) return null;
  const bytes = Buffer.from(base64, 'base64');
  if (bytes.toString('base64') !== base64 || bytes.length < 57
    || !bytes.subarray(0, 8).equals(SIGNATURE)) return null;
  let offset = 8;
  let width = 0;
  let height = 0;
  let ended = false;
  const idat: Buffer[] = [];
  while (offset + 12 <= bytes.length && !ended) {
    const length = bytes.readUInt32BE(offset);
    if (length > bytes.length - offset - 12) return null;
    const typeStart = offset + 4;
    const dataStart = typeStart + 4;
    const dataEnd = dataStart + length;
    const type = bytes.toString('ascii', typeStart, dataStart);
    if (crc32(bytes.subarray(typeStart, dataEnd)) !== bytes.readUInt32BE(dataEnd)) return null;
    if (offset === 8) {
      if (type !== 'IHDR' || length !== 13) return null;
      width = bytes.readUInt32BE(dataStart);
      height = bytes.readUInt32BE(dataStart + 4);
      if (width < 1 || height < 1 || width * height > MAX_PIXELS
        || bytes[dataStart + 8] !== 8 || bytes[dataStart + 9] !== 6
        || bytes[dataStart + 10] !== 0 || bytes[dataStart + 11] !== 0
        || bytes[dataStart + 12] !== 0) return null;
    } else if (type === 'IDAT') {
      idat.push(bytes.subarray(dataStart, dataEnd));
    } else if (type === 'IEND') {
      if (length !== 0 || idat.length === 0 || dataEnd + 4 !== bytes.length) return null;
      ended = true;
    }
    offset = dataEnd + 4;
  }
  if (!ended) return null;
  const rowBytes = width * 4 + 1;
  try {
    const filtered = inflateSync(Buffer.concat(idat), { maxOutputLength: rowBytes * height });
    if (filtered.length !== rowBytes * height) return null;
    const stride = width * 4;
    const pixels = Buffer.alloc(stride * height);
    for (let row = 0; row < height; row++) {
      const filter = filtered[row * rowBytes];
      if (filter === undefined || filter > 4) return null;
      for (let offsetInRow = 0; offsetInRow < stride; offsetInRow++) {
        const dest = row * stride + offsetInRow;
        const left = offsetInRow >= 4 ? (pixels[dest - 4] ?? 0) : 0;
        const up = row > 0 ? (pixels[dest - stride] ?? 0) : 0;
        const upperLeft = row > 0 && offsetInRow >= 4 ? (pixels[dest - stride - 4] ?? 0) : 0;
        const predictor = filter === 1 ? left : filter === 2 ? up
          : filter === 3 ? Math.floor((left + up) / 2)
            : filter === 4 ? paeth(left, up, upperLeft) : 0;
        pixels[dest] = ((filtered[row * rowBytes + 1 + offsetInRow] ?? 0) + predictor) & 255;
      }
    }
    return { width, height, pixels };
  } catch { return null; }
}

export function validPng(base64: unknown): boolean { return decodePng(base64) !== null; }

function chunk(type: string, data: Buffer): Buffer {
  const bytes = Buffer.alloc(data.length + 12);
  bytes.writeUInt32BE(data.length);
  bytes.write(type, 4, 'ascii');
  data.copy(bytes, 8);
  bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), bytes.length - 4);
  return bytes;
}

function encodeScaledPng(image: Decoded, maxSide: number, maxPixels: number): string {
  const scale = Math.min(1, maxSide / Math.max(image.width, image.height),
    Math.sqrt(maxPixels / (image.width * image.height)));
  const width = Math.max(1, Math.floor(image.width * scale));
  const height = Math.max(1, Math.floor(image.height * scale));
  const stride = width * 4 + 1;
  const rows = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y++) {
    const sourceRow = Math.floor((y + 0.5) * image.height / height) * image.width;
    for (let x = 0; x < width; x++) {
      const source = (sourceRow + Math.floor((x + 0.5) * image.width / width)) * 4;
      image.pixels.copy(rows, y * stride + 1 + x * 4, source, source + 4);
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = 6;
  return Buffer.concat([SIGNATURE, chunk('IHDR', header), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))])
    .toString('base64');
}

/** Preserve small renders and fit larger renders into a sharper yet bounded provider preview. */
export function previewPng(base64: string): string | null {
  const image = decodePng(base64);
  if (!image) return null;
  if (image.width <= 640 && image.height <= 640 && image.width * image.height <= 131_072 && base64.length <= 180_000) {
    return base64;
  }
  const first = encodeScaledPng(image, 640, 131_072);
  if (first.length <= 180_000) return first;
  return encodeScaledPng(image, 512, 65_536);
}

export function validChangedFrame(base64: unknown, baseline: unknown): boolean {
  const image = decodePng(base64);
  const before = decodePng(baseline);
  return image !== null && before !== null && image.width === 128 && image.height === 128
    && before.width === image.width && before.height === image.height
    && !image.pixels.equals(before.pixels);
}

/** The three 128px frames must contain pixels and change between times 0 and 0.5. */
export function validAnimatedStrip(base64: unknown): boolean {
  const image = decodePng(base64);
  if (!image || image.width !== 386 || image.height !== 128) return false;
  const { pixels } = image;
  const background = pixels.subarray(0, 4);
  let content = false;
  let changed = false;
  for (let y = 0; y < 128; y++) {
    for (let x = 0; x < 128; x++) {
      const first = (y * 386 + x) * 4;
      const second = (y * 386 + x + 129) * 4;
      for (let channel = 0; channel < 4; channel++) {
        if (pixels[first + channel] !== background[channel]
          || pixels[second + channel] !== background[channel]) content = true;
        if (pixels[second + channel] !== pixels[first + channel]) changed = true;
      }
      if (content && changed) return true;
    }
  }
  return false;
}

/** Measure average channel delta between consecutive frames in a 1px-separated filmstrip PNG. */
export function stripMotionDelta(base64: unknown, frameCount: number): { maxMeanDiff: number; staticFrames: boolean } | null {
  if (!Number.isInteger(frameCount) || frameCount < 2 || frameCount > 16) return null;
  const image = decodePng(base64);
  if (!image) return null;
  const frameWidth = Math.floor((image.width - (frameCount - 1)) / frameCount);
  if (frameWidth < 1 || frameWidth * frameCount + (frameCount - 1) !== image.width) return null;
  const { pixels, width, height } = image;
  const pixelCount = frameWidth * height;
  let maxMeanDiff = 0;
  for (let i = 0; i < frameCount - 1; i++) {
    let sum = 0;
    const xA = i * (frameWidth + 1);
    const xB = (i + 1) * (frameWidth + 1);
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < frameWidth; x++) {
        const a = (y * width + xA + x) * 4;
        const b = (y * width + xB + x) * 4;
        sum += Math.abs((pixels[a] ?? 0) - (pixels[b] ?? 0))
          + Math.abs((pixels[a + 1] ?? 0) - (pixels[b + 1] ?? 0))
          + Math.abs((pixels[a + 2] ?? 0) - (pixels[b + 2] ?? 0))
          + Math.abs((pixels[a + 3] ?? 0) - (pixels[b + 3] ?? 0));
      }
    }
    const mean = sum / (pixelCount * 4);
    if (mean > maxMeanDiff) maxMeanDiff = mean;
  }
  return { maxMeanDiff: Math.round(maxMeanDiff * 100) / 100, staticFrames: maxMeanDiff < 1.0 };
}

/** Stitch two decoded RGBA PNGs side by side with a 2px divider for visual A/B diffing. */
export function composeSideBySidePng(leftBase64: string, rightBase64: string): string | null {
  const left = decodePng(leftBase64);
  const right = decodePng(rightBase64);
  if (!left || !right) return null;
  const height = Math.max(left.height, right.height);
  const gap = 2;
  const width = left.width + gap + right.width;
  if (width * height > MAX_PIXELS) return null;
  const out = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    if (y < left.height) {
      left.pixels.copy(out, y * width * 4, y * left.width * 4, (y + 1) * left.width * 4);
    }
    for (let g = 0; g < gap; g++) {
      const idx = (y * width + left.width + g) * 4;
      out[idx] = 48; out[idx + 1] = 48; out[idx + 2] = 56; out[idx + 3] = 255;
    }
    if (y < right.height) {
      right.pixels.copy(
        out, (y * width + left.width + gap) * 4,
        y * right.width * 4, (y + 1) * right.width * 4,
      );
    }
  }
  return encodeScaledPng({ width, height, pixels: out }, 640, 131_072);
}
