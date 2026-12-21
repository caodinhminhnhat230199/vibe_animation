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
    .toEqual([[1024, 512]]);
  expect(reference.frames[0]!.image).toBe('data:image/jpeg;base64,/9j/AA==');
  expect([...reference.frames[0]!.source!]).toEqual([0x89, 0x50, 0x4e, 0x47]);
});

it('crops model image and tool source to the identical normalized subject box and picks smaller PNG', async () => {
  const width = 200;
  const height = 200;
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      const inSubject = x >= 60 && x < 140 && y >= 50 && y < 130;
      const color = !inSubject
        ? [255, 255, 255, 255]
        : y < 90
          ? (x < 100 ? [20, 140, 240, 255] : [240, 90, 30, 255])
          : (x < 100 ? [40, 200, 90, 255] : [210, 50, 200, 255]);
      rgba.set(color, i);
    }
  }
  const pngHeader = new Uint8Array(new ArrayBuffer(33));
  pngHeader.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
  const view = new DataView(pngHeader.buffer);
  view.setUint32(16, width);
  view.setUint32(20, height);
  vi.stubGlobal('createImageBitmap', vi.fn(async () => ({ width, height, close: vi.fn() })));

  const crops: number[][] = [];
  const sampleBuffers = new WeakMap<HTMLCanvasElement, Uint8ClampedArray>();
  const sampleAt = (u: number, v: number, buf: Uint8ClampedArray, w: number, h: number) => {
    const x = Math.min(w - 1, Math.floor(u * w));
    const y = Math.min(h - 1, Math.floor(v * h));
    const i = (y * w + x) * 4;
    return [buf[i], buf[i + 1], buf[i + 2]];
  };

  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(function (this: HTMLCanvasElement) {
    const canvas = this;
    return {
      globalCompositeOperation: '',
      fillStyle: '',
      fillRect: vi.fn(),
      getImageData: vi.fn(() => ({ data: rgba, width, height })),
      drawImage: vi.fn((...args: unknown[]) => {
        if (args.length === 9) {
          const [, sx, sy, sw, sh, , , dw, dh] = args as [unknown, number, number, number, number, number, number, number, number];
          crops.push([sx, sy, sw, sh, dw, dh]);
          const out = new Uint8ClampedArray(dw * dh * 4);
          for (let y = 0; y < dh; y++) {
            for (let x = 0; x < dw; x++) {
              const srcX = Math.min(width - 1, Math.floor(sx + (x / dw) * sw));
              const srcY = Math.min(height - 1, Math.floor(sy + (y / dh) * sh));
              const si = (srcY * width + srcX) * 4;
              out.set(rgba.subarray(si, si + 4), (y * dw + x) * 4);
            }
          }
          sampleBuffers.set(canvas, out);
        }
      }),
    } as unknown as CanvasRenderingContext2D;
  });

  let modelBuf: Uint8ClampedArray | undefined;
  let sourceBuf: Uint8ClampedArray | undefined;
  let modelSize: [number, number] = [0, 0];
  let sourceSize: [number, number] = [0, 0];
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation(function (this: HTMLCanvasElement, type?: string) {
    if (type === 'image/jpeg') return `data:image/jpeg;base64,/9j/${'A'.repeat(40)}`;
    if (this.width === 90 && this.height === 90) {
      if (!modelBuf) {
        modelBuf = sampleBuffers.get(this);
        modelSize = [this.width, this.height];
      } else {
        sourceBuf = sampleBuffers.get(this);
        sourceSize = [this.width, this.height];
      }
    }
    return 'data:image/png;base64,iVBORw0KGgoAAA==';
  });

  const reference = await prepareReference(new File([pngHeader], 'char.png', { type: 'image/png' }), new AbortController().signal);
  const [frame] = reference.frames;
  expect(frame?.image).toBe('data:image/png;base64,iVBORw0KGgoAAA==');
  expect(frame?.subjectSize).toEqual([80, 80]);
  expect(crops).toEqual([
    [55, 45, 90, 90, 90, 90],
    [55, 45, 90, 90, 90, 90],
  ]);
  for (const [u, v] of [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]] as const) {
    expect(sampleAt(u, v, modelBuf!, modelSize[0], modelSize[1]))
      .toEqual(sampleAt(u, v, sourceBuf!, sourceSize[0], sourceSize[1]));
  }
});

it('does not fall back to an uncropped source PNG when cropping fails, and steps JPEG quality down', async () => {
  const width = 100;
  const height = 100;
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      rgba.set(x >= 30 && x < 70 && y >= 30 && y < 70 ? [10, 20, 30, 255] : [255, 255, 255, 255], (y * width + x) * 4);
    }
  }
  const pngHeader = new Uint8Array(new ArrayBuffer(33));
  pngHeader.set([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82]);
  const view = new DataView(pngHeader.buffer);
  view.setUint32(16, width);
  view.setUint32(20, height);
  const decode = vi.fn(async () => ({ width, height, close: vi.fn() }));
  vi.stubGlobal('createImageBitmap', decode);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    globalCompositeOperation: '',
    fillStyle: '',
    fillRect: vi.fn(),
    drawImage: vi.fn(),
    getImageData: vi.fn(() => ({ data: rgba, width, height })),
  } as unknown as CanvasRenderingContext2D);
  const qualities: Array<number | undefined> = [];
  vi.spyOn(HTMLCanvasElement.prototype, 'toDataURL').mockImplementation((type?: string, quality?: unknown) => {
    if (type === 'image/jpeg') {
      qualities.push(quality as number | undefined);
      return quality === 0.72 ? 'data:image/jpeg;base64,/9j/AAAA' : `data:image/jpeg;base64,/9j/${'A'.repeat(460_000)}`;
    }
    return 'data:image/jpeg;base64,/9j/AA==';
  });
  const reference = await prepareReference(new File([pngHeader], 'crop.png', { type: 'image/png' }), new AbortController().signal);
  expect(qualities).toEqual([0.9, 0.82, 0.72]);
  expect(reference.frames[0]!.image).toBe('data:image/jpeg;base64,/9j/AAAA');
  expect(reference.frames[0]!.source).toBeUndefined();
  expect(decode).toHaveBeenCalledTimes(1);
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
