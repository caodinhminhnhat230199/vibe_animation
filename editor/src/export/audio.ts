import { AAC_FRAME, type AudioTrack } from './mp4';

const RATE = 48_000;
const CHANNELS = 2;
const FADE_SECONDS = 0.05;
/** A sound is decoded whole, which takes many times its size on disk. */
export const MAX_SOUND_BYTES = 50_000_000;

const CONFIG: AudioEncoderConfig = { codec: 'mp4a.40.2', sampleRate: RATE, numberOfChannels: CHANNELS, bitrate: 160_000 };

/** The first `seconds` of `file` as AAC, faded at the very end; a shorter sound is followed by silence. */
export async function encodeSound(file: Blob, seconds: number, signal?: AbortSignal): Promise<AudioTrack> {
  if (file.size > MAX_SOUND_BYTES) throw new Error('The sound file is larger than 50 MB.');
  if (typeof AudioEncoder !== 'function' || !(await AudioEncoder.isConfigSupported(CONFIG)).supported)
    throw new Error('This browser cannot add sound to a video. Remove the sound, or export from Chrome.');
  const length = Math.max(1, Math.round(seconds * RATE));
  const context = new OfflineAudioContext(CHANNELS, length, RATE);
  const decoded = await context.decodeAudioData(await file.arrayBuffer()).catch(() => {
    throw new Error('This sound file cannot be read. Try an MP3, WAV or M4A file.');
  });
  signal?.throwIfAborted();
  const source = new AudioBufferSourceNode(context, { buffer: decoded });
  const gain = new GainNode(context);
  const end = length / RATE;
  gain.gain.setValueAtTime(1, Math.max(0, end - FADE_SECONDS));
  gain.gain.linearRampToValueAtTime(0, end);
  source.connect(gain).connect(context.destination);
  source.start();
  const sound = await context.startRendering();
  signal?.throwIfAborted();

  const samples: Uint8Array<ArrayBuffer>[] = [];
  let description: Uint8Array | undefined;
  let failure: unknown;
  const encoder = new AudioEncoder({
    output(chunk, meta) {
      const d = meta?.decoderConfig?.description;
      if (d) description = ArrayBuffer.isView(d) ? new Uint8Array(d.buffer, d.byteOffset, d.byteLength).slice() : new Uint8Array(d).slice();
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      samples.push(data);
    },
    error(e) { failure ??= e; },
  });
  try {
    encoder.configure(CONFIG);
    const step = AAC_FRAME * 32;
    for (let at = 0; at < length && failure === undefined; at += step) {
      const frames = Math.min(step, length - at);
      const data = new Float32Array(frames * CHANNELS);
      for (let c = 0; c < CHANNELS; c++) data.set(sound.getChannelData(c).subarray(at, at + frames), c * frames);
      const part = new AudioData({
        format: 'f32-planar', sampleRate: RATE, numberOfFrames: frames, numberOfChannels: CHANNELS,
        timestamp: Math.round((at / RATE) * 1e6), data,
      });
      encoder.encode(part);
      part.close();
    }
    if (failure === undefined) await encoder.flush();
    if (failure !== undefined) throw failure;
    if (!description) throw new Error('The sound encoder gave no stream description');
    return { sampleRate: RATE, channels: CHANNELS, description, samples };
  } finally {
    if (encoder.state !== 'closed') encoder.close();
  }
}
