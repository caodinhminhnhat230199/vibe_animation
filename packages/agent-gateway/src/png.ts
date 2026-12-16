import { inflateSync } from 'node:zlib';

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

/** Validate a bounded RGBA8 PNG before treating a browser render result as success. */
export function validPng(base64: unknown): boolean {
  if (typeof base64 !== 'string' || base64.length > MAX_BASE64 || base64.length % 4 !== 0) return false;
  const bytes = Buffer.from(base64, 'base64');
  if (bytes.toString('base64') !== base64 || bytes.length < 57
    || !bytes.subarray(0, 8).equals(SIGNATURE)) return false;
  let offset = 8;
  let width = 0;
  let height = 0;
  let ended = false;
  const idat: Buffer[] = [];
  while (offset + 12 <= bytes.length && !ended) {
    const length = bytes.readUInt32BE(offset);
    if (length > bytes.length - offset - 12) return false;
    const typeStart = offset + 4;
    const dataStart = typeStart + 4;
    const dataEnd = dataStart + length;
    const type = bytes.toString('ascii', typeStart, dataStart);
    if (crc32(bytes.subarray(typeStart, dataEnd)) !== bytes.readUInt32BE(dataEnd)) return false;
    if (offset === 8) {
      if (type !== 'IHDR' || length !== 13) return false;
      width = bytes.readUInt32BE(dataStart);
      height = bytes.readUInt32BE(dataStart + 4);
      if (width < 1 || height < 1 || width * height > MAX_PIXELS
        || bytes[dataStart + 8] !== 8 || bytes[dataStart + 9] !== 6
        || bytes[dataStart + 10] !== 0 || bytes[dataStart + 11] !== 0
        || bytes[dataStart + 12] !== 0) return false;
    } else if (type === 'IDAT') {
      idat.push(bytes.subarray(dataStart, dataEnd));
    } else if (type === 'IEND') {
      if (length !== 0 || idat.length === 0 || dataEnd + 4 !== bytes.length) return false;
      ended = true;
    }
    offset = dataEnd + 4;
  }
  if (!ended) return false;
  const rowBytes = width * 4 + 1;
  try {
    const pixels = inflateSync(Buffer.concat(idat), { maxOutputLength: rowBytes * height });
    if (pixels.length !== rowBytes * height) return false;
    for (let row = 0; row < height; row++) {
      if (pixels[row * rowBytes]! > 4) return false;
    }
  } catch { return false; }
  return true;
}
