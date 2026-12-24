/** Palette index of a pixel that keeps the previous frame's colour. */
const KEEP = 0;
const MAX_COLORS = 255; // plus KEEP
const BINS = 1 << 15; // 5 bits per channel

const u16 = (v: number) => [v & 255, (v >> 8) & 255];

/** GIF's variable-width LZW, split into the format's length-prefixed blocks. */
function lzw(indices: Uint8Array, minSize: number, table: Uint16Array): Uint8Array<ArrayBuffer> {
  const clear = 1 << minSize;
  const packed = new Uint8Array(Math.ceil(indices.length * 1.6) + 16);
  let at = 0;
  let acc = 0;
  let bits = 0;
  let size = minSize + 1;
  let next = clear + 2;
  const emit = (code: number) => {
    acc |= code << bits;
    bits += size;
    while (bits >= 8) {
      packed[at++] = acc & 255;
      acc >>>= 8;
      bits -= 8;
    }
  };
  table.fill(0);
  emit(clear);
  let prefix = indices[0]!;
  for (let i = 1; i < indices.length; i++) {
    const k = indices[i]!;
    const slot = (prefix << 8) | k;
    const known = table[slot]!;
    if (known !== 0) {
      prefix = known;
      continue;
    }
    emit(prefix);
    if (next === 4096) {
      emit(clear);
      table.fill(0);
      next = clear + 2;
      size = minSize + 1;
    } else {
      if (next >= 1 << size) size++;
      table[slot] = next++;
    }
    prefix = k;
  }
  emit(prefix);
  emit(clear + 1);
  if (bits > 0) packed[at++] = acc & 255;

  const out = new Uint8Array(at + Math.ceil(at / 255) + 1);
  let o = 0;
  for (let i = 0; i < at; i += 255) {
    const n = Math.min(255, at - i);
    out[o++] = n;
    out.set(packed.subarray(i, i + n), o);
    o += n;
  }
  return out; // the last byte is the 0-length terminator
}

interface Box { bins: number[]; weight: number; axis: 0 | 1 | 2; spread: number }
const channel = (bin: number, axis: number) => (bin >> (5 * axis)) & 31;

function box(bins: number[], count: Uint32Array): Box {
  let weight = 0;
  const lo = [31, 31, 31];
  const hi = [0, 0, 0];
  for (const b of bins) {
    weight += count[b]!;
    for (let a = 0; a < 3; a++) {
      const v = channel(b, a);
      if (v < lo[a]!) lo[a] = v;
      if (v > hi[a]!) hi[a] = v;
    }
  }
  const spans = [0, 1, 2].map((a) => hi[a]! - lo[a]!);
  const spread = Math.max(...spans);
  return { bins, weight, axis: spans.indexOf(spread) as 0 | 1 | 2, spread };
}

/** Median cut: at most `MAX_COLORS` groups of the used bins, one bin per group while they all fit. */
function groups(used: number[], count: Uint32Array): number[][] {
  if (used.length <= MAX_COLORS) return used.map((b) => [b]);
  const boxes = [box(used, count)];
  while (boxes.length < MAX_COLORS) {
    let widest = 0;
    boxes.forEach((b, i) => {
      if (b.spread * Math.sqrt(b.weight) > boxes[widest]!.spread * Math.sqrt(boxes[widest]!.weight)) widest = i;
    });
    const { bins, axis, weight, spread } = boxes[widest]!;
    if (spread === 0) break;
    bins.sort((a, b) => channel(a, axis) - channel(b, axis));
    let cut = 0;
    let sum = 0;
    while (cut < bins.length - 1 && (cut === 0 || sum < weight / 2)) sum += count[bins[cut++]!]!;
    boxes.splice(widest, 1, box(bins.slice(0, cut), count), box(bins.slice(cut), count));
  }
  return boxes.map((b) => b.bins);
}

/**
 * Writes a looping GIF frame by frame. Each frame has its own palette and stores only the rectangle that changed;
 * inside it, unchanged pixels keep the previous frame. Alpha is ignored: draw on an opaque background.
 */
// ponytail: no dithering, so a wide gradient bands; add error diffusion if that is reported.
export class GifWriter {
  private parts: Uint8Array<ArrayBuffer>[] = [];
  private previous: Uint32Array | undefined;
  /** The last graphic control block: its delay grows while nothing changes. */
  private control: Uint8Array | undefined;
  private count = new Uint32Array(BINS);
  private red = new Float64Array(BINS);
  private green = new Float64Array(BINS);
  private blue = new Float64Array(BINS);
  private indexOf = new Uint8Array(BINS);
  private table = new Uint16Array(4096 << 8);

  constructor(private readonly width: number, private readonly height: number) {
    this.parts.push(new Uint8Array([
      ...new TextEncoder().encode('GIF89a'), ...u16(width), ...u16(height), 0x70, 0, 0,
      0x21, 0xff, 11, ...new TextEncoder().encode('NETSCAPE2.0'), 3, 1, 0, 0, 0, // loop forever
    ]));
  }

  /** Adds `width × height` RGBA pixels shown for `delay` hundredths of a second. */
  add(rgba: Uint8ClampedArray, delay: number): void {
    const { width, height, previous, count, red, green, blue } = this;
    const pixels = new Uint32Array(rgba.slice().buffer);
    let [x0, y0, x1, y1] = [width, height, -1, -1];
    for (let y = 0, i = 0; y < height; y++) {
      for (let x = 0; x < width; x++, i++) {
        if (previous && pixels[i] === previous[i]) continue;
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        y1 = y;
      }
    }
    if (x1 < 0 && this.control) {
      const total = Math.min(65535, this.control[4]! + this.control[5]! * 256 + delay);
      this.control.set(u16(total), 4);
      return;
    }

    const w = x1 - x0 + 1;
    const h = y1 - y0 + 1;
    const cells = new Int32Array(w * h); // colour bin, or -1 for an unchanged pixel
    const used: number[] = [];
    for (let y = 0, o = 0; y < h; y++) {
      for (let x = 0; x < w; x++, o++) {
        const i = (y0 + y) * width + x0 + x;
        if (previous && pixels[i] === previous[i]) {
          cells[o] = -1;
          continue;
        }
        const [r, g, b] = [rgba[i * 4]!, rgba[i * 4 + 1]!, rgba[i * 4 + 2]!];
        const bin = (r >> 3) | ((g >> 3) << 5) | ((b >> 3) << 10);
        cells[o] = bin;
        if (count[bin]!++ === 0) used.push(bin);
        red[bin]! += r;
        green[bin]! += g;
        blue[bin]! += b;
      }
    }

    const found = groups(used, count);
    const minSize = Math.max(2, Math.ceil(Math.log2(found.length + 1)));
    const palette = new Uint8Array(3 << minSize);
    found.forEach((bins, g) => {
      let [n, r, gr, b] = [0, 0, 0, 0];
      for (const bin of bins) {
        this.indexOf[bin] = g + 1;
        n += count[bin]!;
        r += red[bin]!;
        gr += green[bin]!;
        b += blue[bin]!;
      }
      palette.set([Math.round(r / n), Math.round(gr / n), Math.round(b / n)], (g + 1) * 3);
    });
    const indices = new Uint8Array(cells.length);
    for (let i = 0; i < cells.length; i++) indices[i] = cells[i]! < 0 ? KEEP : this.indexOf[cells[i]!]!;
    for (const bin of used) count[bin] = red[bin] = green[bin] = blue[bin] = 0;

    // Disposal 1 (leave in place), transparent index KEEP.
    this.control = new Uint8Array([0x21, 0xf9, 4, 0b0000_0101, ...u16(delay), KEEP, 0]);
    this.parts.push(
      this.control as Uint8Array<ArrayBuffer>,
      new Uint8Array([0x2c, ...u16(x0), ...u16(y0), ...u16(w), ...u16(h), 0x80 | (minSize - 1)]),
      palette,
      new Uint8Array([minSize]),
      lzw(indices, minSize, this.table),
    );
    this.previous = pixels;
  }

  finish(): Blob {
    return new Blob([...this.parts, new Uint8Array([0x3b])], { type: 'image/gif' });
  }
}
