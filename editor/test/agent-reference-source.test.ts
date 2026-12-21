// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest';
import { prepareReference } from '../src/core/agent-reference';

/** jsdom has no HTMLImageElement.decode. */
function setDecode(decode: () => Promise<void>) {
  Object.defineProperty(HTMLImageElement.prototype, 'decode', { value: decode, configurable: true });
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('gives the reference tools a lossless copy up to 1024 px, smaller when it would pass 4 MiB', async () => {
  const header = new Uint8Array(24);
  header.set([0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0x08, 0, 0x10, 0]); // a 4096 × 2048 JPEG
  const decode = vi.fn(async (_file: File, options?: { resizeWidth: number; resizeHeight: number }) =>
    ({ width: options?.resizeWidth ?? 4096, height: options?.resizeHeight ?? 2048, close: vi.fn() }));
  vi.stubGlobal('createImageBitmap', decode);
  const context = { drawImage: vi.fn(), fillRect: vi.fn(), globalCompositeOperation: '', fillStyle: '' };
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(context as unknown as CanvasRenderingContext2D);
  const big = `data:image/png;base64,${btoa('x'.repeat(4 * 1024 * 1024 + 3))}`;
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation(function (this: HTMLCanvasElement, type?: string) {
    if (type === 'image/jpeg') return 'data:image/jpeg;base64,/9j/AA==';
    return this.width === 1024 ? big : 'data:image/png;base64,iVBORw==';
  });
  const reference = await prepareReference(new File([header], 'photo.jpg', { type: 'image/jpeg' }), new AbortController().signal);
  expect(decode.mock.calls.map(([, options]) => options && [options.resizeWidth, options.resizeHeight]))
    .toEqual([[512, 256], [1024, 512], [768, 384]]);
  expect(reference.frames[0]!.image).toBe('data:image/jpeg;base64,/9j/AA==');
  expect([...reference.frames[0]!.source!]).toEqual([0x89, 0x50, 0x4e, 0x47]);
});

it('prepares an SVG: a rendering for the model, a sharp PNG for the raster tools, the file for exact import', async () => {
  const drawn: number[][] = [];
  const context = { drawImage: vi.fn((...args: number[]) => drawn.push(args.slice(-2))), fillRect: vi.fn(), globalCompositeOperation: '', fillStyle: '' };
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(context as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation((type?: string) =>
    (type === 'image/jpeg' ? 'data:image/jpeg;base64,/9j/AA==' : 'data:image/png;base64,iVBORw=='));
  setDecode(vi.fn().mockResolvedValue(undefined));
  vi.spyOn(HTMLImageElement.prototype, 'naturalWidth', 'get').mockReturnValue(24);
  vi.spyOn(HTMLImageElement.prototype, 'naturalHeight', 'get').mockReturnValue(12);
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: vi.fn(() => 'blob:svg'), revokeObjectURL: vi.fn() }));
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12"><rect width="24" height="12"/></svg>';
  const reference = await prepareReference(new File([svg], 'icon.svg', { type: 'image/svg+xml' }), new AbortController().signal);
  const [frame] = reference.frames;
  expect(frame).toMatchObject({ image: 'data:image/jpeg;base64,/9j/AA==', format: 'svg', vector: svg });
  expect([...frame!.source!]).toEqual([0x89, 0x50, 0x4e, 0x47]);
  // A 24 px icon still reaches the model at 512 px, and the raster tools at 1024 px.
  expect(drawn).toEqual([[512, 256], [1024, 512]]);
});

it('refuses an SVG it cannot read or that is too big', async () => {
  setDecode(vi.fn().mockRejectedValue(new Error('EncodingError')));
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: vi.fn(() => 'blob:svg'), revokeObjectURL: vi.fn() }));
  await expect(prepareReference(new File(['<svg'], 'broken.svg', { type: '' }), new AbortController().signal))
    .rejects.toThrow('Could not read the SVG.');
  const huge = new File(['x'.repeat(4 * 1024 * 1024 + 1)], 'huge.svg', { type: 'image/svg+xml' });
  await expect(prepareReference(huge, new AbortController().signal)).rejects.toThrow('Choose an SVG under 4 MiB.');
});
