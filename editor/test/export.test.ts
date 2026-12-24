import { describe, expect, it } from 'vitest';
import { GifWriter } from '../src/export/gif';
import { writeMp4 } from '../src/export/mp4';
import { avcCodec, frameSize } from '../src/export/video';
import { decodePayload, encodePayload } from '../src/viewer/payload';

interface Decoded { delay: number; rect: number[]; pixels: number[] }

/** A small GIF reader: composited RGB pixels (0xRRGGBB) after each frame. */
function readGif(b: Uint8Array): { width: number; height: number; frames: Decoded[] } {
  const u16 = (at: number) => b[at]! | (b[at + 1]! << 8);
  const width = u16(6);
  const height = u16(8);
  const screen = new Array<number>(width * height).fill(-1);
  const frames: Decoded[] = [];
  let delay = 0;
  let at = 13;
  while (b[at] !== 0x3b) {
    if (b[at] === 0x21) {
      if (b[at + 1] === 0xf9) delay = u16(at + 4);
      at += 2;
      while (b[at] !== 0) at += b[at]! + 1;
      at++;
      continue;
    }
    expect(b[at]).toBe(0x2c);
    const rect = [u16(at + 1), u16(at + 3), u16(at + 5), u16(at + 7)];
    const colors = 2 << (b[at + 9]! & 7);
    const palette = b.subarray(at + 10, at + 10 + colors * 3);
    at += 10 + colors * 3;
    const minSize = b[at++]!;
    const data: number[] = [];
    while (b[at] !== 0) {
      data.push(...b.subarray(at + 1, at + 1 + b[at]!));
      at += b[at]! + 1;
    }
    at++;
    const clear = 1 << minSize;
    let table: number[][] = [];
    let size = 0;
    let previous: number[] | undefined;
    const reset = () => {
      table = Array.from({ length: clear + 2 }, (_, i) => (i < clear ? [i] : []));
      size = minSize + 1;
      previous = undefined;
    };
    reset();
    const out: number[] = [];
    for (let bit = 0; ;) {
      let code = 0;
      for (let i = 0; i < size; i++, bit++) code |= ((data[bit >> 3]! >> (bit & 7)) & 1) << i;
      if (code === clear) { reset(); continue; }
      if (code === clear + 1) break;
      const entry: number[] = table[code] ?? [...previous!, previous![0]!];
      out.push(...entry);
      if (previous && table.length < 4096) table.push([...previous, entry[0]!]);
      if (table.length === 1 << size && size < 12) size++;
      previous = entry;
    }
    expect(out.length).toBe(rect[2]! * rect[3]!);
    out.forEach((index, i) => {
      if (index === 0) return;
      const pixel = (rect[1]! + Math.floor(i / rect[2]!)) * width + rect[0]! + (i % rect[2]!);
      screen[pixel] = (palette[index * 3]! << 16) | (palette[index * 3 + 1]! << 8) | palette[index * 3 + 2]!;
    });
    frames.push({ delay, rect, pixels: [...screen] });
  }
  return { width, height, frames };
}

const image = (width: number, height: number, color: (x: number, y: number) => number) => {
  const out = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    const c = color(i % width, Math.floor(i / width));
    out.set([c >> 16, (c >> 8) & 255, c & 255, 255], i * 4);
  }
  return out;
};
const bytesOf = async (blob: Blob) => new Uint8Array(await blob.arrayBuffer());

describe('GifWriter', () => {
  it('keeps flat colours exact, stores only what changed and merges still frames', async () => {
    const gif = new GifWriter(40, 30);
    const square = (left: number) => (x: number, y: number) => (x >= left && x < left + 5 && y >= 10 && y < 15 ? 0xec6143 : 0x3a2bcc);
    gif.add(image(40, 30, square(2)), 4);
    gif.add(image(40, 30, square(2)), 4);
    gif.add(image(40, 30, square(3)), 4);
    const { width, height, frames } = readGif(await bytesOf(gif.finish()));
    expect([width, height, frames.length]).toEqual([40, 30, 2]);
    expect(frames.map((f) => f.delay)).toEqual([8, 4]);
    expect(frames[1]!.rect).toEqual([2, 10, 6, 5]);
    for (const [i, left] of [2, 3].entries())
      expect(frames[i]!.pixels).toEqual(Array.from({ length: 1200 }, (_, p) => square(left)(p % 40, Math.floor(p / 40))));
  });

  it('reduces thousands of colours without drifting far and survives a full code table', async () => {
    const color = (x: number, y: number) => (x << 16) | (y << 8) | ((x * 7 + y * 13) & 255);
    const gif = new GifWriter(256, 256);
    gif.add(image(256, 256, color), 4);
    const { frames } = readGif(await bytesOf(gif.finish()));
    let error = 0;
    frames[0]!.pixels.forEach((c, i) => {
      const want = color(i % 256, i >> 8);
      for (const s of [16, 8, 0]) error += Math.abs(((c >> s) & 255) - ((want >> s) & 255));
    });
    expect(error / (256 * 256 * 3)).toBeLessThan(16);
  });
});

describe('writeMp4', () => {
  it('puts the index first and points it at the samples', async () => {
    const samples = [{ data: new Uint8Array([1, 2, 3]), key: true }, { data: new Uint8Array([4, 5]), key: false }];
    const b = await bytesOf(writeMp4({ width: 64, height: 36, fps: 30, description: new Uint8Array([1, 100, 0, 31]), samples }));
    const view = new DataView(b.buffer);
    const boxes: [string, number][] = [];
    for (let at = 0; at < b.length; at += view.getUint32(at)) boxes.push([String.fromCharCode(...b.subarray(at + 4, at + 8)), at]);
    expect(boxes.map(([type]) => type)).toEqual(['ftyp', 'moov', 'mdat']);
    const find = (type: string) => Buffer.from(b).indexOf(type) + 8; // past the version and flags
    const dataAt = view.getUint32(find('stco') + 4);
    expect([...b.subarray(dataAt, dataAt + 5)]).toEqual([1, 2, 3, 4, 5]);
    expect([view.getUint32(find('stsz') + 8), view.getUint32(find('stsz') + 12)]).toEqual([3, 2]);
    expect([view.getUint32(find('stss')), view.getUint32(find('stss') + 4)]).toEqual([1, 1]);
    expect(view.getUint32(find('mdhd') + 12) / view.getUint32(find('mdhd') + 8)).toBeCloseTo(2 / 30);
  });

  it('adds a sound track that starts and stops with the picture', async () => {
    const samples = [{ data: new Uint8Array([1, 2, 3]), key: true }, { data: new Uint8Array([4, 5]), key: false }];
    const sound = { sampleRate: 48000, channels: 2, description: new Uint8Array([0x11, 0x90]), samples: [new Uint8Array([6, 7]), new Uint8Array([8])] };
    const b = await bytesOf(writeMp4({ width: 64, height: 36, fps: 30, description: new Uint8Array([1, 100, 0, 31]), samples }, sound));
    const view = new DataView(b.buffer);
    const second = (type: string) => Buffer.from(b).lastIndexOf(type) + 8;
    const dataAt = view.getUint32(second('stco') + 4);
    expect([...b.subarray(dataAt)]).toEqual([6, 7, 8]);
    expect([view.getUint32(second('mdhd') + 8), view.getUint32(second('mdhd') + 12)]).toEqual([48000, 2048]);
    const movie = Buffer.from(b).indexOf('mvhd') + 8;
    expect(view.getUint32(second('elst') + 4)).toBe(view.getUint32(movie + 12)); // both in the movie's ticks
    expect(Buffer.from(b).lastIndexOf(Buffer.from([5, 2, 0x11, 0x90]))).toBeGreaterThan(0);
  });

  it('refuses an empty clip', () => {
    expect(() => writeMp4({ width: 2, height: 2, fps: 30, description: new Uint8Array(), samples: [] })).toThrow('No video frames');
  });
});

describe('video sizes', () => {
  it('fits the longer side with even sides', () => {
    expect(frameSize(360, 640, 1080)).toEqual([608, 1080]);
    expect(frameSize(300, 300, 480)).toEqual([480, 480]);
    expect(frameSize(5000, 10, 720)).toEqual([720, 16]);
  });

  it('asks for the lowest level that fits', () => {
    expect(avcCodec(720, 720, 30)).toBe('avc1.64001f');
    expect(avcCodec(1080, 1920, 30)).toBe('avc1.640028');
    expect(avcCodec(1080, 1920, 60)).toBe('avc1.64002a');
    expect(avcCodec(1920, 1920, 60)).toBe('avc1.640033');
  });
});

describe('link payload', () => {
  const bytes = Uint8Array.from({ length: 5000 }, (_, i) => (i * i) & 255);

  it('round trips the document, its title and what plays', async () => {
    const payload = { bytes, title: 'Mèo & <bạn>', artboard: 'Card', machine: 'Nút bấm' };
    expect(await decodePayload(await encodePayload(payload))).toEqual(payload);
    expect(await decodePayload(await encodePayload({ bytes, title: '' }))).toEqual({ bytes, title: '', artboard: undefined, machine: undefined });
  });

  it('explains a missing or cut link', async () => {
    await expect(decodePayload('')).rejects.toThrow('no animation');
    await expect(decodePayload((await encodePayload({ bytes, title: '' })).slice(0, 200))).rejects.toThrow('damaged');
    await expect(decodePayload('d=%%%')).rejects.toThrow('damaged');
  });

  it('stops unpacking a bomb', async () => {
    const packed = await encodePayload({ bytes: new Uint8Array(65 * 1024 * 1024), title: '' });
    await expect(decodePayload(packed)).rejects.toThrow('too large');
  });
});
