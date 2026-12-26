import { expect, it, vi } from 'vitest';
import { fitSize, imageBytes, isImage } from '../src/io/image';

it('takes_png_and_jpeg_by_name_or_type', () => {
  expect(isImage({ name: 'a.PNG', type: '' })).toBe(true);
  expect(isImage({ name: 'a.jpeg', type: '' })).toBe(true);
  expect(isImage({ name: 'image', type: 'image/png' })).toBe(true); // a pasted screenshot
  expect(isImage({ name: 'a.svg', type: 'image/svg+xml' })).toBe(false);
  expect(isImage({ name: 'a.gif', type: 'image/gif' })).toBe(false);
});

it('fits_a_photo_into_four_megapixels_and_shrinks_each_round', () => {
  expect(fitSize(800, 600, 0)).toEqual([800, 600]);
  const [w, h] = fitSize(4032, 3024, 0);
  expect(w * h).toBeLessThanOrEqual(4 * 1024 * 1024);
  expect(w / h).toBeCloseTo(4 / 3, 2);
  expect(fitSize(4032, 3024, 1)[0]).toBeLessThan(w);
  expect(Math.max(...fitSize(1200, 6000, 0))).toBeLessThanOrEqual(4096);
  expect(fitSize(8000, 500, 0)).toEqual([4096, 256]);
  expect(fitSize(100000, 1, 40)).toEqual([1, 1]); // ends
});

it('refuses_a_huge_picture_before_decoding_it', async () => {
  const header = new DataView(new ArrayBuffer(33));
  [0x89504e47, 0x0d0a1a0a, 13, 0x49484452, 16000, 16000].forEach((v, i) => header.setUint32(i * 4, v));
  const decode = vi.fn();
  vi.stubGlobal('createImageBitmap', decode);
  await expect(imageBytes(new Blob([header.buffer]))).rejects.toThrow('up to 64 megapixels');
  await expect(imageBytes(new Blob(['no picture']))).rejects.toThrow('dimensions');
  expect(decode).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
});
