import { afterEach, expect, it, vi } from 'vitest';
import { prepareReference } from '../src/core/agent-reference';

afterEach(() => vi.unstubAllGlobals());

function pngHeader(width: number, height: number): Uint8Array<ArrayBuffer> {
  const header = new Uint8Array(new ArrayBuffer(33));
  header.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
  const view = new DataView(header.buffer);
  view.setUint32(16, width);
  view.setUint32(20, height);
  return header;
}

it('rejects oversized image dimensions before invoking the decoder and reports actual dimensions', async () => {
  const decode = vi.fn().mockRejectedValue(new Error('decoder invoked'));
  vi.stubGlobal('createImageBitmap', decode);
  const pixelOverflow = new File([pngHeader(16384, 16384)], 'oversized.png', { type: 'image/png' });
  await expect(prepareReference(pixelOverflow, new AbortController().signal)).rejects.toThrow('16384×16384 (268.4 MP)');
  const sideOverflow = new File([pngHeader(32769, 100)], 'wide.png', { type: 'image/png' });
  await expect(prepareReference(sideOverflow, new AbortController().signal)).rejects.toThrow('32769×100');
  expect(decode).not.toHaveBeenCalled();
});

it('rejects zero-dimension PNG and JPEG headers as unreadable dimensions', async () => {
  const decode = vi.fn().mockRejectedValue(new Error('decoder invoked'));
  vi.stubGlobal('createImageBitmap', decode);
  const zeroPng = new File([pngHeader(0, 100)], 'zero.png', { type: 'image/png' });
  await expect(prepareReference(zeroPng, new AbortController().signal)).rejects.toThrow('Could not read the JPEG or PNG dimensions.');
  const zeroJpegHeader = new Uint8Array(24);
  zeroJpegHeader.set([0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 100, 0, 0]);
  const zeroJpeg = new File([zeroJpegHeader], 'zero.jpg', { type: 'image/jpeg' });
  await expect(prepareReference(zeroJpeg, new AbortController().signal)).rejects.toThrow('Could not read the JPEG or PNG dimensions.');
  expect(decode).not.toHaveBeenCalled();
});

it('accepts JPEG dimensions from a frame header and rejects a mismatched format', async () => {
  const header = new Uint8Array(24);
  header.set([0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 64, 0, 96]);
  const decode = vi.fn().mockRejectedValue(new Error('decoder reached'));
  vi.stubGlobal('createImageBitmap', decode);
  const signal = new AbortController().signal;
  await expect(prepareReference(new File([header], 'example.jpg', { type: 'image/jpeg' }), signal))
    .rejects.toThrow('decoder reached');
  await expect(prepareReference(new File([header], 'example.png', { type: 'image/png' }), signal))
    .rejects.toThrow('Could not read the JPEG or PNG dimensions');
  expect(decode).toHaveBeenCalledTimes(1);
});

it('accepts large and tall screenshots up to 128 MP / 32,768 px and requests bounded non-zero resize dimensions', async () => {
  const decode = vi.fn().mockRejectedValue(new Error('decoder reached'));
  vi.stubGlobal('createImageBitmap', decode);
  const cases: Array<[number, number, number, number]> = [
    [6000, 4000, 1024, 683],
    [8192, 8192, 1024, 1024],
    [2000, 20000, 102, 1024],
    [10, 32768, 1, 1024],
  ];
  for (const [width, height, resizeWidth, resizeHeight] of cases) {
    const file = new File([pngHeader(width, height)], `shot-${width}x${height}.png`, { type: 'image/png' });
    await expect(prepareReference(file, new AbortController().signal)).rejects.toThrow('decoder reached');
    expect(decode).toHaveBeenLastCalledWith(file, { resizeWidth, resizeHeight, resizeQuality: 'high' });
  }
});

it('keeps the decoder busy until the native decode settles after cancellation', async () => {
  const header = new Uint8Array(24);
  header.set([0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 64, 0, 96]);
  const close = vi.fn();
  let finish: (bitmap: { close: () => void }) => void = () => {};
  const pending = new Promise<{ close: () => void }>((resolve) => { finish = resolve; });
  const decode = vi.fn().mockReturnValue(pending);
  vi.stubGlobal('createImageBitmap', decode);
  const file = new File([header], 'example.jpg', { type: 'image/jpeg' });
  const controller = new AbortController();
  const first = prepareReference(file, controller.signal);
  await vi.waitFor(() => expect(decode).toHaveBeenCalledTimes(1));
  controller.abort();
  await expect(prepareReference(file, new AbortController().signal)).rejects.toThrow('already being prepared');
  finish({ close });
  await expect(first).rejects.toMatchObject({ name: 'AbortError' });
  expect(close).toHaveBeenCalledTimes(1);
  expect(decode).toHaveBeenCalledTimes(1);
});
