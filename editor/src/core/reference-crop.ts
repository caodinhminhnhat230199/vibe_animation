export interface CropBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SubjectCrop {
  box: CropBox;
  subjectWidth: number;
  subjectHeight: number;
  cropped: boolean;
}

const FLAT_BG_TOLERANCE = 22;
const TRANSPARENT_ALPHA_MAX = 8;
const CROP_PADDING_RATIO = 0.06;

function nearRgb(
  rgba: Uint8ClampedArray,
  offset: number,
  r: number,
  g: number,
  b: number,
): boolean {
  return rgba[offset + 3] === 255
    && Math.abs(rgba[offset]! - r) <= FLAT_BG_TOLERANCE
    && Math.abs(rgba[offset + 1]! - g) <= FLAT_BG_TOLERANCE
    && Math.abs(rgba[offset + 2]! - b) <= FLAT_BG_TOLERANCE;
}

/**
 * Finds the subject bounding box with 6% padding on each side using the same background rule as
 * the core's `raster_parts::flat_background` (plus transparent-corner detection).
 * Non-uniform opaque photos return the full image uncropped.
 */
export function subjectCropBox(
  rgba: Uint8ClampedArray,
  width: number,
  height: number,
): SubjectCrop {
  const full = (): SubjectCrop => ({
    box: { x: 0, y: 0, width, height },
    subjectWidth: width,
    subjectHeight: height,
    cropped: false,
  });
  if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1 || rgba.length < width * height * 4) {
    return full();
  }
  const corners = [0, width - 1, (height - 1) * width, width * height - 1];
  const r0 = rgba[0]!;
  const g0 = rgba[1]!;
  const b0 = rgba[2]!;
  const flatOpaqueBg = corners.every((idx) => nearRgb(rgba, idx * 4, r0, g0, b0));
  const transparentBg = !flatOpaqueBg && corners.every((idx) => rgba[idx * 4 + 3]! <= TRANSPARENT_ALPHA_MAX);
  if (!flatOpaqueBg && !transparentBg) {
    return full();
  }

  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < height; y++) {
    const rowOffset = y * width;
    for (let x = 0; x < width; x++) {
      const offset = (rowOffset + x) * 4;
      const isForeground = flatOpaqueBg
        ? !nearRgb(rgba, offset, r0, g0, b0)
        : rgba[offset + 3]! > TRANSPARENT_ALPHA_MAX;
      if (isForeground) {
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
    }
  }
  if (maxX < minX || maxY < minY) {
    return full();
  }

  const subjectWidth = maxX - minX + 1;
  const subjectHeight = maxY - minY + 1;
  const padX = Math.round(subjectWidth * CROP_PADDING_RATIO);
  const padY = Math.round(subjectHeight * CROP_PADDING_RATIO);
  const x = Math.max(0, minX - padX);
  const y = Math.max(0, minY - padY);
  const right = Math.min(width, maxX + 1 + padX);
  const bottom = Math.min(height, maxY + 1 + padY);
  const boxWidth = right - x;
  const boxHeight = bottom - y;
  return {
    box: { x, y, width: boxWidth, height: boxHeight },
    subjectWidth,
    subjectHeight,
    cropped: x > 0 || y > 0 || boxWidth < width || boxHeight < height,
  };
}
