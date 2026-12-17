const MAX_HEADER_BYTES = 1024 * 1024;
const MAX_SOURCE_PIXELS = 16 * 1024 * 1024;
const PNG_SIGNATURE = 0x89504e47;
const PNG_SIGNATURE_END = 0x0d0a1a0a;
const PNG_IHDR = 0x49484452;

export function checkSourceDimensions(width: number, height: number): void {
  if (width < 1 || height < 1 || width > 8192 || height > 8192 || width * height > MAX_SOURCE_PIXELS) {
    throw new Error('The reference source is too large. Choose media up to 16 megapixels.');
  }
}

function jpegSize(header: DataView): [number, number] | null {
  if (header.getUint16(0) !== 0xffd8) return null;
  for (let position = 2; position + 3 < header.byteLength;) {
    if (header.getUint8(position++) !== 0xff) return null;
    while (position < header.byteLength && header.getUint8(position) === 0xff) position++;
    if (position + 2 >= header.byteLength) return null;
    const marker = header.getUint8(position++);
    if (marker === 0xda || marker === 0xd9) return null;
    const length = header.getUint16(position);
    if (length < 2 || position + length > header.byteLength) return null;
    const frameHeader = marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);
    if (frameHeader && length >= 8) return [header.getUint16(position + 5), header.getUint16(position + 3)];
    position += length;
  }
  return null;
}

export async function checkImageDimensions(file: File): Promise<void> {
  const header = new DataView(await file.slice(0, MAX_HEADER_BYTES).arrayBuffer());
  let size: [number, number] | null = null;
  if (header.byteLength >= 24) {
    if (file.type === 'image/png' && header.getUint32(0) === PNG_SIGNATURE
      && header.getUint32(4) === PNG_SIGNATURE_END && header.getUint32(8) === 13 && header.getUint32(12) === PNG_IHDR) {
      size = [header.getUint32(16), header.getUint32(20)];
    } else if (file.type === 'image/jpeg') {
      size = jpegSize(header);
    }
  }
  if (!size) throw new Error('Could not read the JPEG or PNG dimensions.');
  checkSourceDimensions(...size);
}
