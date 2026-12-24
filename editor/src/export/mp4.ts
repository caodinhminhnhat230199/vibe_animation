/** One encoded H.264 picture, in decode order (which must also be display order: no B-frames). */
export interface Sample { data: Uint8Array<ArrayBuffer>; key: boolean }

export interface Mp4Track {
  width: number;
  height: number;
  fps: number;
  /** The `avcC` record (`VideoDecoderConfig.description` of an `avc` format encoder). */
  description: Uint8Array;
  samples: Sample[];
}

/** Audio samples in one AAC packet. */
export const AAC_FRAME = 1024;
/** Silence an AAC encoder puts first: Apple's, and near enough the others', which differ by a few hundredths of a second at most. */
const AAC_DELAY = 2112;

export interface AudioTrack {
  sampleRate: number;
  channels: number;
  /** The AudioSpecificConfig (`AudioDecoderConfig.description` of an `aac` format encoder). */
  description: Uint8Array;
  /** One AAC packet each. */
  samples: Uint8Array<ArrayBuffer>[];
}

const TICKS = 256; // per frame
const u8 = (...v: number[]) => new Uint8Array(v);
const u16 = (...v: number[]) => u8(...v.flatMap((n) => [n >>> 8, n]));
const u32 = (...v: number[]) => u8(...v.flatMap((n) => [n >>> 24, n >>> 16, n >>> 8, n]));
const text = (s: string) => new TextEncoder().encode(s);

function join(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

const box = (type: string, ...parts: Uint8Array[]) => {
  const body = join(parts);
  return join([u32(body.length + 8), text(type), body]);
};
const full = (type: string, flags: number, ...parts: Uint8Array[]) => box(type, u32(flags), ...parts);

const MATRIX = u32(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000);
const numbers = (list: number[]) => join(list.map((n) => u32(n)));

interface Track {
  id: number;
  kind: 'vide' | 'soun';
  /** Ticks a second, and the length of every sample in them. */
  scale: number;
  ticks: number;
  sizes: number[];
  /** How long the track plays, in the movie's ticks, and the sample tick it starts from. */
  shown: number;
  from: number;
  dataAt: number;
  entry: Uint8Array;
  header: Uint8Array;
  volume: number;
  size: [number, number];
  keys?: Uint8Array;
}

/** One track whose samples lie together at `dataAt`. */
function trak(t: Track): Uint8Array<ArrayBuffer> {
  const count = t.sizes.length;
  const stbl = box('stbl',
    full('stsd', 0, u32(1), t.entry),
    full('stts', 0, u32(1, count, t.ticks)),
    t.keys ?? u8(),
    full('stsc', 0, u32(1, 1, count, 1)),
    full('stsz', 0, u32(0, count), numbers(t.sizes)),
    full('stco', 0, u32(1, t.dataAt)));
  return box('trak',
    full('tkhd', 3, u32(0, 0, t.id, 0, t.shown, 0, 0, 0), u16(t.volume, 0), MATRIX, u32(t.size[0] * 65536, t.size[1] * 65536)),
    // Skips the encoder's silence at the start of a sound, and stops the sound with the picture.
    box('edts', full('elst', 0, u32(1, t.shown, t.from, 0x10000))),
    box('mdia',
      full('mdhd', 0, u32(0, 0, t.scale, count * t.ticks), u16(0x55c4, 0)),
      full('hdlr', 0, u32(0), text(t.kind), u32(0, 0, 0), text('vbie\0')),
      box('minf', t.header, box('dinf', full('dref', 0, u32(1), full('url ', 1))), stbl)));
}

/** An MPEG-4 descriptor; the ones here stay under 128 bytes. */
const descriptor = (tag: number, ...parts: Uint8Array[]) => {
  const body = join(parts);
  return join([u8(tag, body.length), body]);
};

function moov(t: Mp4Track, audio: AudioTrack | undefined, videoAt: number, audioAt: number): Uint8Array<ArrayBuffer> {
  const { width, height, samples } = t;
  const scale = t.fps * TICKS;
  const shown = samples.length * TICKS;
  const keys = samples.flatMap((s, i) => (s.key ? [i + 1] : []));
  const avc1 = box('avc1',
    u32(0), u16(0, 1), u32(0, 0, 0, 0), u16(width, height), u32(0x480000, 0x480000, 0), u16(1),
    new Uint8Array(32), u16(24, 0xffff),
    box('avcC', t.description),
    // BT.709 video range, what `video.ts` asks the encoder for; without it players guess from the size.
    box('colr', text('nclx'), u16(1, 1, 1), u8(0)));
  const picture = trak({
    id: 1, kind: 'vide', scale, ticks: TICKS, sizes: samples.map((s) => s.data.length), shown, from: 0, dataAt: videoAt,
    entry: avc1, header: full('vmhd', 1, u32(0, 0)), volume: 0, size: [width, height],
    keys: full('stss', 0, u32(keys.length), numbers(keys)),
  });
  const sound = audio && trak({
    id: 2, kind: 'soun', scale: audio.sampleRate, ticks: AAC_FRAME, sizes: audio.samples.map((s) => s.length), shown, from: AAC_DELAY, dataAt: audioAt,
    entry: box('mp4a',
      u32(0), u16(0, 1), u32(0, 0), u16(audio.channels, 16, 0, 0), u32(audio.sampleRate * 65536),
      full('esds', 0, descriptor(3, u16(2), u8(0),
        descriptor(4, u8(0x40, 0x15, 0, 0, 0), u32(0, 0), descriptor(5, audio.description)),
        descriptor(6, u8(2))))),
    header: full('smhd', 0, u32(0)), volume: 0x100, size: [0, 0],
  });
  return box('moov',
    full('mvhd', 0, u32(0, 0, scale, shown, 0x10000, 0x1000000, 0, 0), MATRIX, u32(0, 0, 0, 0, 0, 0, 3)),
    picture, sound ?? u8());
}

/**
 * An MP4 with an H.264 track and, given `audio`, an AAC one; the index comes first, so a player can start before the
 * file has loaded.
 */
// ponytail: all the picture, then all the sound; interleave them if a minute-long clip ever stutters over a slow link.
export function writeMp4(track: Mp4Track, audio?: AudioTrack): Blob {
  if (track.samples.length === 0) throw new Error('No video frames to write');
  const ftyp = box('ftyp', text('isom'), u32(512), text('isomiso2avc1mp41'));
  const pictures = track.samples.reduce((n, s) => n + s.data.length, 0);
  const size = (audio?.samples ?? []).reduce((n, s) => n + s.length, 8 + pictures);
  if (size > 0xffff0000) throw new Error('The video is too large');
  const head = ftyp.length + moov(track, audio, 0, 0).length + 8;
  return new Blob(
    [ftyp, moov(track, audio, head, head + pictures), u32(size), text('mdat'), ...track.samples.map((s) => s.data), ...(audio?.samples ?? [])],
    { type: 'video/mp4' },
  );
}
