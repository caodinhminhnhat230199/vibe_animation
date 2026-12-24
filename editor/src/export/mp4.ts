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

function moov(t: Mp4Track, dataAt: number): Uint8Array<ArrayBuffer> {
  const { width, height, samples } = t;
  const scale = t.fps * TICKS;
  const duration = samples.length * TICKS;
  const keys = samples.flatMap((s, i) => (s.key ? [i + 1] : []));
  const avc1 = box('avc1',
    u32(0), u16(0, 1), u32(0, 0, 0, 0), u16(width, height), u32(0x480000, 0x480000, 0), u16(1),
    new Uint8Array(32), u16(24, 0xffff),
    box('avcC', t.description),
    // BT.709 video range, what `video.ts` asks the encoder for; without it players guess from the size.
    box('colr', text('nclx'), u16(1, 1, 1), u8(0)));
  const stbl = box('stbl',
    full('stsd', 0, u32(1), avc1),
    full('stts', 0, u32(1, samples.length, TICKS)),
    full('stss', 0, u32(keys.length), numbers(keys)),
    full('stsc', 0, u32(1, 1, samples.length, 1)),
    full('stsz', 0, u32(0, samples.length), numbers(samples.map((s) => s.data.length))),
    full('stco', 0, u32(1, dataAt)));
  const minf = box('minf',
    full('vmhd', 1, u32(0, 0)),
    box('dinf', full('dref', 0, u32(1), full('url ', 1))),
    stbl);
  const mdia = box('mdia',
    full('mdhd', 0, u32(0, 0, scale, duration), u16(0x55c4, 0)),
    full('hdlr', 0, u32(0), text('vide'), u32(0, 0, 0), text('vbie\0')),
    minf);
  const trak = box('trak',
    full('tkhd', 3, u32(0, 0, 1, 0, duration, 0, 0, 0, 0), MATRIX, u32(width * 65536, height * 65536)),
    mdia);
  return box('moov',
    full('mvhd', 0, u32(0, 0, scale, duration, 0x10000, 0x1000000, 0, 0), MATRIX, u32(0, 0, 0, 0, 0, 0, 2)),
    trak);
}

/** An MP4 with one H.264 track; the index comes first, so a player can start before the file has loaded. */
export function writeMp4(track: Mp4Track): Blob {
  if (track.samples.length === 0) throw new Error('No video frames to write');
  const ftyp = box('ftyp', text('isom'), u32(512), text('isomiso2avc1mp41'));
  const size = track.samples.reduce((n, s) => n + s.data.length, 8);
  if (size > 0xffff0000) throw new Error('The video is too large');
  const head = ftyp.length + moov(track, 0).length + 8;
  return new Blob(
    [ftyp, moov(track, head), u32(size), text('mdat'), ...track.samples.map((s) => s.data)],
    { type: 'video/mp4' },
  );
}
