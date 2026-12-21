import { motionTiming, type LumaSample } from './motion-timing';
import { checkImageDimensions, checkVideoDimensions } from './reference-dimensions';

export interface ReferenceFrame { image: string; time?: number; source?: Uint8Array; timing?: string }
export interface AgentReference { name: string; frames: ReferenceFrame[] }
export type AgentModel =
  | 'mock'
  | 'deepseek-flash'
  | 'deepseek-v4-pro'
  /** An agent CLI signed in on this computer (core/local-agents.ts). */
  | 'claude'
  | 'codex'
  | 'gemini';

const MAX_FILE_BYTES = 50 * 1024 * 1024;
const MAX_IMAGE_LENGTH = 180_000;
const FRAME_SIDE = 512;
/** The editor's own reference tools (parts, trace) read a sharper copy than the model sees; the core reads ≤ 4 MiB. */
const SOURCE_SIDES = [1024, 768, FRAME_SIDE];
const MAX_SOURCE_BYTES = 4 * 1024 * 1024;
/** Timing samples: small grayscale frames at up to 12 per second, at most 48. */
const TIMING_SIDE = 64;
const TIMING_SAMPLES = 48;
const IMAGE_TYPES = ['image/jpeg', 'image/png'];
// The native decoder can outlive the panel that started it.
let decodingImage = false;

function snapshot(source: CanvasImageSource, width: number, height: number): ReferenceFrame {
  if (width < 1 || height < 1) throw new Error('The reference has no visible frames.');
  const scale = Math.min(1, FRAME_SIDE / Math.max(width, height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Could not prepare the reference image.');
  context.drawImage(source, 0, 0, canvas.width, canvas.height);
  context.globalCompositeOperation = 'destination-over';
  context.fillStyle = '#fff';
  context.fillRect(0, 0, canvas.width, canvas.height);
  const image = canvas.toDataURL('image/jpeg', 0.78);
  if (image.length > MAX_IMAGE_LENGTH || !image.startsWith('data:image/jpeg;base64,')) {
    throw new Error('The reference frame is too large to attach.');
  }
  return { image };
}

/**
 * A lossless PNG of the image for the editor's reference tools, at the largest of `SOURCE_SIDES` that fits the
 * core's 4 MiB limit. The model's copy is a 512 px JPEG: cutting parts from it gave blurry, blocky artwork.
 */
async function sourcePng(file: File, width: number, height: number, signal: AbortSignal): Promise<Uint8Array | undefined> {
  for (const side of SOURCE_SIDES) {
    const scale = Math.min(1, side / Math.max(width, height));
    const bitmap = scale < 1 ? await createImageBitmap(file, {
      resizeWidth: Math.max(1, Math.round(width * scale)),
      resizeHeight: Math.max(1, Math.round(height * scale)),
      resizeQuality: 'high',
    }) : await createImageBitmap(file);
    try {
      signal.throwIfAborted();
      const canvas = document.createElement('canvas');
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      canvas.getContext('2d')?.drawImage(bitmap, 0, 0);
      const png = canvas.toDataURL('image/png');
      const bytes = png.startsWith('data:image/png;base64,') ? base64Bytes(png) : undefined;
      if (bytes && bytes.length <= MAX_SOURCE_BYTES) return bytes;
    } finally {
      bitmap.close();
    }
    if (scale === 1) break;
  }
  return undefined;
}

export function base64Bytes(image: string): Uint8Array {
  return Uint8Array.from(atob(image.slice(image.indexOf(',') + 1)), (c) => c.charCodeAt(0));
}

/** PNGs with orientation metadata use the same pixels as the displayed reference. */
function originalPng(bytes: Uint8Array): boolean {
  const data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  for (let at = 8; at + 12 <= bytes.length;) {
    const length = data.getUint32(at);
    const type = data.getUint32(at + 4);
    if (type === 0x65584966 || length > bytes.length - at - 12) return false; // eXIf
    if (type === 0x49454e44) return true; // IEND
    at += length + 12;
  }
  return false;
}

function mediaEvent(media: HTMLVideoElement, name: string, signal: AbortSignal): Promise<void> {
  signal.throwIfAborted();
  return new Promise((resolve, reject) => {
    const stop = new AbortController();
    const options = { once: true, signal: stop.signal };
    media.addEventListener(name, () => { stop.abort(); resolve(); }, options);
    media.addEventListener('error', () => {
      stop.abort();
      reject(new Error('This browser cannot decode the selected video.'));
    }, options);
    signal.addEventListener('abort', () => { stop.abort(); reject(signal.reason); }, options);
  });
}

/** Motion timing of the whole video from small grayscale samples; undefined when the canvas is unavailable. */
async function videoTiming(video: HTMLVideoElement, signal: AbortSignal): Promise<string | undefined> {
  const scale = TIMING_SIDE / Math.max(video.videoWidth, video.videoHeight);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(video.videoWidth * scale));
  canvas.height = Math.max(1, Math.round(video.videoHeight * scale));
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) return undefined;
  const count = Math.min(TIMING_SAMPLES, Math.max(3, Math.ceil(video.duration * 12) + 1));
  const samples: LumaSample[] = [];
  for (let i = 0; i < count; i++) {
    const time = (video.duration * 0.999 * i) / (count - 1);
    if (time !== video.currentTime) {
      const sought = mediaEvent(video, 'seeked', signal);
      video.currentTime = time;
      await sought;
    }
    context.drawImage(video, 0, 0, canvas.width, canvas.height);
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
    const luma = new Uint8Array(canvas.width * canvas.height);
    for (let p = 0; p < luma.length; p++) {
      luma[p] = Math.round(0.299 * data[4 * p] + 0.587 * data[4 * p + 1] + 0.114 * data[4 * p + 2]);
    }
    samples.push({ time, luma });
  }
  return motionTiming(samples, canvas.width, canvas.height);
}

async function videoFrames(file: File, signal: AbortSignal): Promise<ReferenceFrame[]> {
  const video = document.createElement('video');
  const url = URL.createObjectURL(file);
  try {
    video.preload = 'metadata';
    video.muted = true;
    const loaded = mediaEvent(video, 'loadedmetadata', signal);
    video.src = url;
    await loaded;
    if (!Number.isFinite(video.duration) || video.duration <= 0 || video.duration > 300) {
      throw new Error('Choose a video up to 5 minutes long.');
    }
    checkVideoDimensions(video.videoWidth, video.videoHeight);
    if (video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA) {
      const decoded = mediaEvent(video, 'loadeddata', signal);
      video.preload = 'auto';
      await decoded;
    }
    const frames: ReferenceFrame[] = [];
    for (const fraction of [0, 1 / 3, 2 / 3, 0.95]) {
      const time = video.duration * fraction;
      if (time !== video.currentTime) {
        const sought = mediaEvent(video, 'seeked', signal);
        video.currentTime = time;
        await sought;
      }
      checkVideoDimensions(video.videoWidth, video.videoHeight);
      frames.push({ ...snapshot(video, video.videoWidth, video.videoHeight), time });
    }
    // Timing is a bonus: a slow seek or an unreadable canvas keeps the frames without it.
    const timing = await videoTiming(video, signal).catch(() => undefined);
    return timing ? [{ ...frames[0], timing }, ...frames.slice(1)] : frames;
  } finally {
    video.removeAttribute('src');
    video.load();
    URL.revokeObjectURL(url);
  }
}

export async function prepareReference(file: File, cancel: AbortSignal): Promise<AgentReference> {
  if (file.size === 0 || file.size > MAX_FILE_BYTES) throw new Error('Choose a reference under 50 MiB.');
  const signal = AbortSignal.any([cancel, AbortSignal.timeout(15_000)]);
  if (file.type.startsWith('video/')) return { name: file.name, frames: await videoFrames(file, signal) };
  if (!IMAGE_TYPES.includes(file.type)) throw new Error('Choose a JPEG, PNG or browser-supported video.');
  const [width, height] = await checkImageDimensions(file);
  signal.throwIfAborted();
  if (decodingImage) throw new Error('An image is already being prepared. Try again shortly.');
  decodingImage = true;
  let bitmap: ImageBitmap | undefined;
  try {
    const scale = FRAME_SIDE / Math.max(width, height);
    bitmap = Math.max(width, height) <= FRAME_SIDE ? await createImageBitmap(file)
      : await createImageBitmap(file, {
        resizeWidth: Math.max(1, Math.round(width * scale)),
        resizeHeight: Math.max(1, Math.round(height * scale)),
        resizeQuality: 'high',
      });
    signal.throwIfAborted();
    const png = file.type === 'image/png';
    const bytes = png && file.size <= 4 * 1024 * 1024 && width * height <= 4 * 1024 * 1024
      ? new Uint8Array(await file.arrayBuffer()) : undefined;
    signal.throwIfAborted();
    const original = bytes && originalPng(bytes) ? bytes : undefined;
    const frame = snapshot(bitmap, bitmap.width, bitmap.height);
    const source = original ?? await sourcePng(file, width, height, signal);
    if (source) frame.source = source;
    return { name: file.name, frames: [frame] };
  } finally {
    bitmap?.close();
    decodingImage = false;
  }
}
