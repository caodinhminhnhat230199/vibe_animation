import { motionTiming, type LumaSample } from './motion-timing';
import { subjectCropBox, type CropBox } from './reference-crop';
import { checkImageDimensions, checkVideoDimensions } from './reference-dimensions';

/**
 * `image` is what the model sees (up to 1024 px JPEG/PNG for cropped stills, 512 px JPEG for video/SVG).
 * `source` is the sharper lossless PNG the editor's reference tools read, cropped to the same normalized box.
 * `vector` is an attached SVG file's text (`format: 'svg'`), which `import_reference_svg` imports exactly.
 */
export interface ReferenceFrame {
  image: string;
  time?: number;
  source?: Uint8Array;
  timing?: string;
  vector?: string;
  format?: 'svg';
  /** Set when `analyze_reference` classifies a still raster frame as flat art. */
  kind?: 'flat';
  /** Compact upfront `analyze_reference` summary (≤ 600 chars) sent to the gateway. */
  analysis?: string;
  /** Original subject dimensions [width, height] in source pixels (not sent to gateway). */
  subjectSize?: [number, number];
}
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
const MAX_IMAGE_LENGTH = 450_000;
const FRAME_SIDE = 512;
const STILL_FRAME_SIDE = 1024;
const MAX_FULL_DECODE_SIDE = 2048;
const MAX_FULL_DECODE_PIXELS = 4 * 1024 * 1024;
/** The editor's own reference tools (parts, trace) read a sharper copy than the model sees; the core reads ≤ 4 MiB. */
const SOURCE_SIDES = [1024, 768, FRAME_SIDE];
const MAX_SOURCE_BYTES = 4 * 1024 * 1024;
/** Timing samples: small grayscale frames at up to 12 per second, at most 48. */
const TIMING_SIDE = 128;
const TIMING_SAMPLES = 48;
const IMAGE_TYPES = ['image/jpeg', 'image/png'];
const JPEG_QUALITIES = [0.9, 0.82, 0.72] as const;
// The native decoder can outlive the panel that started it.
let decodingImage = false;

/** `upscale`: a vector source renders at full size however small its own size is. */
function snapshot(source: CanvasImageSource, width: number, height: number, upscale = false): ReferenceFrame {
  if (width < 1 || height < 1) throw new Error('The reference has no visible frames.');
  const scale = upscale ? FRAME_SIDE / Math.max(width, height) : Math.min(1, FRAME_SIDE / Math.max(width, height));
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

function croppedModelImage(source: CanvasImageSource, box: CropBox): string {
  const scale = Math.min(1, STILL_FRAME_SIDE / Math.max(box.width, box.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(box.width * scale));
  canvas.height = Math.max(1, Math.round(box.height * scale));
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Could not prepare the reference image.');
  context.drawImage(source, box.x, box.y, box.width, box.height, 0, 0, canvas.width, canvas.height);
  context.globalCompositeOperation = 'destination-over';
  context.fillStyle = '#fff';
  context.fillRect(0, 0, canvas.width, canvas.height);
  const png = canvas.toDataURL('image/png');
  const validPng = png.startsWith('data:image/png;base64,iVBORw0KGgo') ? png : undefined;
  const firstJpeg = canvas.toDataURL('image/jpeg', JPEG_QUALITIES[0]);
  if (validPng && (!firstJpeg.startsWith('data:image/jpeg;base64,') || validPng.length < firstJpeg.length)
    && validPng.length <= MAX_IMAGE_LENGTH) {
    return validPng;
  }
  for (const quality of JPEG_QUALITIES) {
    const jpeg = quality === JPEG_QUALITIES[0] ? firstJpeg : canvas.toDataURL('image/jpeg', quality);
    if (jpeg.startsWith('data:image/jpeg;base64,') && jpeg.length <= MAX_IMAGE_LENGTH) {
      return jpeg;
    }
  }
  throw new Error('The reference frame is too large to attach.');
}

function croppedSourcePng(source: CanvasImageSource, box: CropBox): Uint8Array | undefined {
  let prev = '';
  for (const side of SOURCE_SIDES) {
    const scale = Math.min(1, side / Math.max(box.width, box.height));
    const width = Math.max(1, Math.round(box.width * scale));
    const height = Math.max(1, Math.round(box.height * scale));
    const key = `${width}x${height}`;
    if (key === prev) continue;
    prev = key;
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext('2d');
    if (!context) continue;
    context.drawImage(source, box.x, box.y, box.width, box.height, 0, 0, width, height);
    const png = canvas.toDataURL('image/png');
    const bytes = png.startsWith('data:image/png;base64,') ? base64Bytes(png) : undefined;
    if (bytes && bytes.length <= MAX_SOURCE_BYTES) return bytes;
  }
  return undefined;
}

function detectCrop(source: CanvasImageSource, width: number, height: number) {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext('2d');
  if (!context || typeof context.getImageData !== 'function') {
    return { box: { x: 0, y: 0, width, height }, subjectWidth: width, subjectHeight: height, cropped: false };
  }
  context.drawImage(source, 0, 0, width, height);
  const { data } = context.getImageData(0, 0, width, height);
  return subjectCropBox(data, width, height);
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
      const bytes = canvasPng(bitmap, bitmap.width, bitmap.height);
      if (bytes) return bytes;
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

/** `source` drawn at `width` × `height` as PNG bytes, or undefined past the core's limit. */
function canvasPng(source: CanvasImageSource, width: number, height: number): Uint8Array | undefined {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  canvas.getContext('2d')?.drawImage(source, 0, 0, width, height);
  const png = canvas.toDataURL('image/png');
  const bytes = png.startsWith('data:image/png;base64,') ? base64Bytes(png) : undefined;
  return bytes && bytes.length <= MAX_SOURCE_BYTES ? bytes : undefined;
}

const MAX_SVG_BYTES = 4 * 1024 * 1024;
const isSvg = (file: File) => file.type === 'image/svg+xml' || /\.svg$/i.test(file.name);

/** An SVG file: the model sees a 512 px rendering, the raster tools a 1024 px PNG, and `vector` keeps the file. */
async function svgReference(file: File, signal: AbortSignal): Promise<AgentReference> {
  if (file.size > MAX_SVG_BYTES) throw new Error('Choose an SVG under 4 MiB.');
  const vector = await file.text();
  signal.throwIfAborted();
  // Drawn through an <img>, the SVG runs no scripts and loads nothing external.
  const url = URL.createObjectURL(new Blob([vector], { type: 'image/svg+xml' }));
  try {
    const image = new Image();
    image.src = url;
    try { await image.decode(); } catch { throw new Error('Could not read the SVG.'); }
    signal.throwIfAborted();
    const [width, height] = image.naturalWidth > 0 && image.naturalHeight > 0
      ? [image.naturalWidth, image.naturalHeight] : [FRAME_SIDE, FRAME_SIDE];
    const frame = snapshot(image, width, height, true);
    const source = SOURCE_SIDES.map((side) => side / Math.max(width, height))
      .reduce<Uint8Array | undefined>((found, scale) => found
        ?? canvasPng(image, Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))), undefined);
    return { name: file.name, frames: [{ ...frame, format: 'svg', vector, ...(source && { source }) }] };
  } finally {
    URL.revokeObjectURL(url);
  }
}

export async function prepareReference(file: File, cancel: AbortSignal): Promise<AgentReference> {
  if (file.size === 0 || file.size > MAX_FILE_BYTES) throw new Error('Choose a reference under 50 MiB.');
  const signal = AbortSignal.any([cancel, AbortSignal.timeout(15_000)]);
  if (isSvg(file)) return svgReference(file, signal);
  if (file.type.startsWith('video/')) return { name: file.name, frames: await videoFrames(file, signal) };
  if (!IMAGE_TYPES.includes(file.type)) throw new Error('Choose a JPEG, PNG, SVG or browser-supported video.');
  const [width, height] = await checkImageDimensions(file);
  signal.throwIfAborted();
  if (decodingImage) throw new Error('An image is already being prepared. Try again shortly.');
  decodingImage = true;
  let bitmap: ImageBitmap | undefined;
  try {
    const canDecodeFull = Math.max(width, height) <= MAX_FULL_DECODE_SIDE && width * height <= MAX_FULL_DECODE_PIXELS;
    const scale = STILL_FRAME_SIDE / Math.max(width, height);
    bitmap = canDecodeFull ? await createImageBitmap(file)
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
    const crop = detectCrop(bitmap, bitmap.width, bitmap.height);
    const subjectSize: [number, number] = [
      Math.max(1, Math.round(crop.subjectWidth * (width / bitmap.width))),
      Math.max(1, Math.round(crop.subjectHeight * (height / bitmap.height))),
    ];
    const image = croppedModelImage(bitmap, crop.box);
    const frame: ReferenceFrame = { image, subjectSize };
    const source = crop.cropped
      ? croppedSourcePng(bitmap, crop.box)
      : (original ?? croppedSourcePng(bitmap, crop.box) ?? await sourcePng(file, width, height, signal));
    if (source) frame.source = source;
    return { name: file.name, frames: [frame] };
  } finally {
    bitmap?.close();
    decodingImage = false;
  }
}
