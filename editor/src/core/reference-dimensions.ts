const MAX_HEADER_BYTES = 1024 * 1024;
const MAX_VIDEO_PIXELS = 16_000_000;
const MAX_IMAGE_PIXELS = 128_000_000;
const MAX_IMAGE_SIDE = 32_768;
const PNG_SIGNATURE = 0x89504e47;
const PNG_SIGNATURE_END = 0x0d0a1a0a;
const PNG_IHDR = 0x49484452;

export function checkVideoDimensions(width: number, height: number): void {
  if (width < 1 || height < 1 || width > 8192 || height > 8192 || width * height > MAX_VIDEO_PIXELS) {
    throw new Error('The reference source is too large. Choose video up to 16 megapixels and 8192 pixels per side.');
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

export async function checkImageDimensions(file: File): Promise<[number, number]> {
  return imageDimensions(new DataView(await file.slice(0, MAX_HEADER_BYTES).arrayBuffer()), file.type);
}

/** The width and height that a PNG or JPEG header declares, read before anything is decoded. Throws over `maxPixels`. */
export function imageDimensions(header: DataView, type: string, maxPixels = MAX_IMAGE_PIXELS): [number, number] {
  let size: [number, number] | null = null;
  if (header.byteLength >= 24) {
    if (type === 'image/png' && header.getUint32(0) === PNG_SIGNATURE
      && header.getUint32(4) === PNG_SIGNATURE_END && header.getUint32(8) === 13 && header.getUint32(12) === PNG_IHDR) {
      size = [header.getUint32(16), header.getUint32(20)];
    } else if (type === 'image/jpeg') {
      size = jpegSize(header);
    }
  }
  if (!size || size[0] < 1 || size[1] < 1) throw new Error('Could not read the JPEG or PNG dimensions.');
  const [width, height] = size;
  if (width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || width * height > maxPixels) {
    const megapixels = (width * height / 1_000_000).toFixed(1);
    throw new Error(`The image is ${width}×${height} (${megapixels} MP). Choose an image up to ${maxPixels / 1_000_000} megapixels and 32,768 pixels per side.`);
  }
  return size;
}
