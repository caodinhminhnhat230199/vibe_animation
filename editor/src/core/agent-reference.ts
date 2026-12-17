import { checkImageDimensions, checkVideoDimensions } from './reference-dimensions';

export interface ReferenceFrame { image: string; time?: number }
export interface AgentReference { name: string; frames: ReferenceFrame[] }
export type AgentModel = 'mock' | 'deepseek-flash' | 'deepseek-v4-pro';

const MAX_FILE_BYTES = 50 * 1024 * 1024;
const MAX_IMAGE_LENGTH = 180_000;
const FRAME_SIDE = 512;
const IMAGE_TYPES = ['image/jpeg', 'image/png'];
// The native decoder can outlive the panel that started it.
let decodingImage = false;

function snapshot(source: CanvasImageSource, width: number, height: number): string {
  if (width < 1 || height < 1) throw new Error('The reference has no visible frames.');
  const scale = Math.min(1, FRAME_SIDE / Math.max(width, height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Could not prepare the reference image.');
  context.fillStyle = '#fff';
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.drawImage(source, 0, 0, canvas.width, canvas.height);
  const image = canvas.toDataURL('image/jpeg', 0.78);
  if (image.length > MAX_IMAGE_LENGTH || !image.startsWith('data:image/jpeg;base64,')) {
    throw new Error('The reference frame is too large to attach.');
  }
  return image;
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
      frames.push({ image: snapshot(video, video.videoWidth, video.videoHeight), time });
    }
    return frames;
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
    return { name: file.name, frames: [{ image: snapshot(bitmap, bitmap.width, bitmap.height) }] };
  } finally {
    bitmap?.close();
    decodingImage = false;
  }
}
