import { expect, it } from 'vitest';
import { fitSize, isImage } from '../src/io/image';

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
  expect(fitSize(100000, 1, 40)).toEqual([1, 1]); // ends
});
