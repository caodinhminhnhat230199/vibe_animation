import { describe, expect, it } from 'vitest';
import { subjectCropBox } from '../src/core/reference-crop';

function makeImage(
  width: number,
  height: number,
  bg: [number, number, number, number],
  draw?: (x: number, y: number) => [number, number, number, number] | null,
): Uint8ClampedArray {
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const color = draw?.(x, y) ?? bg;
      const offset = (y * width + x) * 4;
      rgba[offset] = color[0];
      rgba[offset + 1] = color[1];
      rgba[offset + 2] = color[2];
      rgba[offset + 3] = color[3];
    }
  }
  return rgba;
}

describe('subjectCropBox', () => {
  it('crops a 2000x2000 flat-background reference around a 600px subject so it spans >= 85%', () => {
    const rgba = makeImage(2000, 2000, [250, 250, 250, 255], (x, y) => {
      if (x >= 700 && x < 1300 && y >= 700 && y < 1300) return [240, 80, 120, 255];
      // Slight corner/background drift within tolerance 22 must still be treated as background.
      if (x === 1999 && y === 1999) return [232, 234, 240, 255];
      return null;
    });
    const crop = subjectCropBox(rgba, 2000, 2000);
    expect(crop.cropped).toBe(true);
    expect(crop.subjectWidth).toBe(600);
    expect(crop.subjectHeight).toBe(600);
    expect(crop.subjectWidth / crop.box.width).toBeGreaterThanOrEqual(0.85);
    expect(crop.subjectHeight / crop.box.height).toBeGreaterThanOrEqual(0.85);
    expect(crop.box).toEqual({ x: 664, y: 664, width: 672, height: 672 });
  });

  it('crops transparent-background images using alpha corners', () => {
    const rgba = makeImage(200, 100, [0, 0, 0, 0], (x, y) =>
      (x >= 50 && x < 100 && y >= 25 && y < 75 ? [20, 180, 90, 255] : null));
    const crop = subjectCropBox(rgba, 200, 100);
    expect(crop.cropped).toBe(true);
    expect(crop.subjectWidth).toBe(50);
    expect(crop.subjectHeight).toBe(50);
    expect(crop.box).toEqual({ x: 47, y: 22, width: 56, height: 56 });
  });

  it('leaves non-uniform opaque photos and solid-only images uncropped', () => {
    const photo = makeImage(100, 100, [10, 20, 30, 255], (x, y) =>
      (x === 99 && y === 99 ? [200, 150, 100, 255] : null));
    expect(subjectCropBox(photo, 100, 100)).toEqual({
      box: { x: 0, y: 0, width: 100, height: 100 },
      subjectWidth: 100,
      subjectHeight: 100,
      cropped: false,
    });
    const solid = makeImage(64, 48, [255, 255, 255, 255]);
    expect(subjectCropBox(solid, 64, 48)).toEqual({
      box: { x: 0, y: 0, width: 64, height: 48 },
      subjectWidth: 64,
      subjectHeight: 48,
      cropped: false,
    });
    expect(subjectCropBox(new Uint8ClampedArray(0), 0, 10).cropped).toBe(false);
    expect(subjectCropBox(new Uint8ClampedArray(4), Number.NaN, 1).cropped).toBe(false);
  });

  it('clamps padding to image edges', () => {
    const rgba = makeImage(100, 100, [255, 255, 255, 255], (x, y) =>
      (x >= 1 && x < 60 && y >= 1 && y < 60 ? [10, 10, 200, 255] : null));
    const crop = subjectCropBox(rgba, 100, 100);
    expect(crop.box).toEqual({ x: 0, y: 0, width: 64, height: 64 });
    expect(crop.cropped).toBe(true);
  });
});
