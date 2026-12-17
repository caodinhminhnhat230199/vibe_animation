import { afterEach, expect, it, vi } from 'vitest';
import { prepareReference } from '../src/core/agent-reference';

afterEach(() => vi.unstubAllGlobals());

it('rejects oversized image dimensions before invoking the decoder', async () => {
  const header = new Uint8Array(33);
  header.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
  const view = new DataView(header.buffer);
  view.setUint32(16, 8192);
  view.setUint32(20, 8192);
  const decode = vi.fn().mockRejectedValue(new Error('decoder invoked'));
  vi.stubGlobal('createImageBitmap', decode);
  const file = new File([header], 'oversized.png', { type: 'image/png' });
  await expect(prepareReference(file, new AbortController().signal)).rejects.toThrow('source is too large');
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

it('accepts a large screenshot and asks the browser for a smaller bitmap', async () => {
  const header = new Uint8Array(33);
  header.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
  const view = new DataView(header.buffer);
  view.setUint32(16, 6000);
  view.setUint32(20, 4000);
  const decode = vi.fn().mockRejectedValue(new Error('decoder reached'));
  vi.stubGlobal('createImageBitmap', decode);
  const file = new File([header], 'screenshot.png', { type: 'image/png' });
  await expect(prepareReference(file, new AbortController().signal)).rejects.toThrow('decoder reached');
  expect(decode).toHaveBeenCalledWith(file, { resizeWidth: 512, resizeQuality: 'high' });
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
