import { encodeSound } from './audio';
import type { ClipPlayer } from './clip';
import { GifWriter } from './gif';
import { writeMp4, type AudioTrack, type Sample } from './mp4';

/** GIF delays are whole hundredths of a second and browsers slow down anything under 2, so 25 fps is the safe rate. */
export const GIF_FPS = 25;

export interface VideoOptions {
  format: 'mp4' | 'gif';
  /** Pixels on the longer side. */
  longSide: number;
  seconds: number;
  /** MP4 only. */
  fps: number;
  /** MP4 only: a sound file that plays from the start. */
  sound?: Blob;
  signal?: AbortSignal;
  onProgress?: (done: number) => void;
}

export const canEncodeMp4 = () => typeof VideoEncoder === 'function' && typeof VideoFrame === 'function';

/** The artboard scaled so its longer side is `longSide`; H.264 needs even sides. */
export function frameSize(width: number, height: number, longSide: number): [number, number] {
  const scale = longSide / Math.max(width, height);
  const side = (v: number) => Math.max(16, Math.round((v * scale) / 2) * 2);
  return [side(width), side(height)];
}

/** The lowest H.264 High profile level that allows this size and rate: older phones refuse a level they lack. */
export function avcCodec(width: number, height: number, fps: number): string {
  const blocks = Math.ceil(width / 16) * Math.ceil(height / 16);
  const levels: [number, number, string][] = [
    [3600, 108_000, '1f'], [8192, 245_760, '28'], [8704, 522_240, '2a'],
  ];
  const level = levels.find(([size, rate]) => blocks <= size && blocks * fps <= rate)?.[2] ?? '33';
  return `avc1.6400${level}`;
}

/** Lets the page paint and take clicks; unlike a timer it is not slowed in a background tab. */
export const breathe = () => new Promise<void>((resolve) => {
  const { port1, port2 } = new MessageChannel();
  port1.onmessage = () => {
    port1.close();
    resolve();
  };
  port2.postMessage(0);
});

interface Sink { add(canvas: HTMLCanvasElement, ctx: CanvasRenderingContext2D, index: number): Promise<void> | void; finish(): Promise<Blob>; close(): void }

function gifSink(width: number, height: number): Sink {
  const gif = new GifWriter(width, height);
  return {
    add: (_, ctx) => gif.add(ctx.getImageData(0, 0, width, height).data, 100 / GIF_FPS),
    finish: async () => gif.finish(),
    close: () => {},
  };
}

async function mp4Sink(width: number, height: number, fps: number, audio?: AudioTrack): Promise<Sink> {
  if (!canEncodeMp4()) throw new Error('This browser cannot make MP4 videos. Export a GIF instead.');
  const config: VideoEncoderConfig = {
    codec: avcCodec(width, height, fps), width, height, framerate: fps,
    bitrate: Math.max(2_000_000, Math.round(width * height * fps * 0.12)),
    avc: { format: 'avc' },
  };
  if (!(await VideoEncoder.isConfigSupported(config)).supported)
    throw new Error('This browser cannot make an MP4 of this size. Try a smaller size or a GIF.');
  const samples: Sample[] = [];
  let description: Uint8Array | undefined;
  let failure: unknown;
  let last = -1;
  const encoder = new VideoEncoder({
    output(chunk, meta) {
      const d = meta?.decoderConfig?.description;
      if (d) description = d instanceof ArrayBuffer || d instanceof SharedArrayBuffer
        ? new Uint8Array(d).slice() : new Uint8Array(d.buffer, d.byteOffset, d.byteLength).slice();
      if (chunk.timestamp <= last) failure ??= new Error('The video encoder reordered frames');
      last = chunk.timestamp;
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      samples.push({ data, key: chunk.type === 'key' });
    },
    error(e) { failure ??= e; },
  });
  encoder.configure(config);
  const check = () => { if (failure !== undefined) throw failure; };
  return {
    async add(canvas, _, index) {
      while (encoder.encodeQueueSize > 4 && failure === undefined) await breathe();
      check();
      const frame = new VideoFrame(canvas, { timestamp: Math.round((index * 1e6) / fps), duration: Math.round(1e6 / fps) });
      try {
        encoder.encode(frame, { keyFrame: index % (fps * 2) === 0 });
      } finally {
        frame.close();
      }
    },
    async finish() {
      await encoder.flush();
      check();
      if (!description) throw new Error('The video encoder gave no stream description');
      return writeMp4({ width, height, fps, description, samples }, audio);
    },
    close() { if (encoder.state !== 'closed') encoder.close(); },
  };
}

/** Plays `clip` from its start into a video. The caller closes the clip. Rejects with an AbortError when cancelled. */
export async function renderVideo(clip: ClipPlayer, options: VideoOptions): Promise<Blob> {
  const { format, longSide, seconds, signal, onProgress } = options;
  const fps = format === 'gif' ? GIF_FPS : options.fps;
  const [width, height] = frameSize(clip.width, clip.height, longSide);
  const canvas = document.createElement('canvas');
  Object.assign(canvas, { width, height });
  const ctx = canvas.getContext('2d', { willReadFrequently: format === 'gif' });
  if (!ctx) throw new Error('2d canvas context unavailable');
  const frames = Math.max(1, Math.round(seconds * fps));
  // First, so a sound that cannot be used says so before the long part.
  const audio = options.sound && format === 'mp4' ? await encodeSound(options.sound, frames / fps, signal) : undefined;
  const sink = format === 'gif' ? gifSink(width, height) : await mp4Sink(width, height, fps, audio);
  try {
    for (let i = 0; i < frames; i++) {
      signal?.throwIfAborted();
      if (i > 0) clip.advance(1 / fps);
      await clip.draw(ctx, width, height);
      await sink.add(canvas, ctx, i);
      onProgress?.((i + 1) / frames);
      await breathe();
    }
    signal?.throwIfAborted();
    const blob = await sink.finish();
    signal?.throwIfAborted();
    return blob;
  } finally {
    sink.close();
  }
}
