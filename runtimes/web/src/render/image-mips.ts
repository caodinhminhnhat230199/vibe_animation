/** A cached image level with the dimensions of its actual pixels. */
interface Level {
  image: CanvasImageSource;
  width: number;
  height: number;
  read?: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
}

type CanvasContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
type CreateLayer = (width: number, height: number) => CanvasContext;

export function imageSize(image: CanvasImageSource): [number, number] {
  const source = image as { naturalWidth?: number; naturalHeight?: number; width?: number; height?: number };
  return [Number(source.naturalWidth || source.width || 0), Number(source.naturalHeight || source.height || 0)];
}

export function projectedPixelScale(transform: DOMMatrix, scaleX = 1, scaleY = 1): number {
  return Math.min(Math.hypot(transform.a, transform.b) * scaleX, Math.hypot(transform.c, transform.d) * scaleY);
}

function halve(source: ImageData, next: ImageData): void {
  const src = source.data;
  const dst = next.data;
  const { width, height } = source;
  const { width: w, height: h } = next;
  for (let y = 0; y < h; y++) {
    const top = y * height;
    const bottom = (y + 1) * height;
    for (let x = 0; x < w; x++) {
      const left = x * width;
      const right = (x + 1) * width;
      let alpha = 0;
      let red = 0;
      let green = 0;
      let blue = 0;
      for (let sy = Math.floor(top / h); sy < Math.ceil(bottom / h); sy++) {
        const wy = Math.min(bottom, (sy + 1) * h) - Math.max(top, sy * h);
        for (let sx = Math.floor(left / w); sx < Math.ceil(right / w); sx++) {
          const wx = Math.min(right, (sx + 1) * w) - Math.max(left, sx * w);
          const i = (sy * width + sx) * 4;
          const covered = wx * wy * src[i + 3];
          alpha += covered;
          red += src[i] * covered;
          green += src[i + 1] * covered;
          blue += src[i + 2] * covered;
        }
      }
      const i = (y * w + x) * 4;
      if (alpha > 0) {
        dst[i] = red / alpha;
        dst[i + 1] = green / alpha;
        dst[i + 2] = blue / alpha;
        dst[i + 3] = alpha / (width * height);
      }
    }
  }
}

export class ImageMipmaps {
  private readonly levels: Level[];
  private failed = false;

  constructor(image: CanvasImageSource, private readonly createLayer: CreateLayer) {
    const [width, height] = imageSize(image);
    this.levels = [{ image, width, height }];
  }

  sample(scale: number): CanvasImageSource {
    const base = this.levels[0]!;
    if (!(scale > 0 && scale <= 0.5) || base.width < 1 || base.height < 1
      || base.width > 4096 || base.height > 4096) return base.image;
    const level = Math.min(12, Math.floor(-Math.log2(Math.max(scale, Number.MIN_VALUE))));
    try {
      while (!this.failed && this.levels.length <= level) {
        const previous = this.levels.at(-1)!;
        if (previous.width === 1 && previous.height === 1) break;
        const width = Math.max(1, Math.floor(previous.width / 2));
        const height = Math.max(1, Math.floor(previous.height / 2));
        const layer = this.createLayer(width, height);
        if ((previous.width === 1 || previous.width === width * 2)
          && (previous.height === 1 || previous.height === height * 2)) {
          // At an exact half step every bilinear sample averages its four source texels.
          layer.imageSmoothingQuality = 'low';
          layer.drawImage(previous.image, 0, 0, width, height);
        } else {
          // Odd dimensions need area weights to retain the outermost row and column.
          const read = previous.read ?? this.createLayer(previous.width, previous.height);
          if (!previous.read) read.drawImage(previous.image, 0, 0);
          const next = layer.createImageData(width, height);
          halve(read.getImageData(0, 0, previous.width, previous.height), next);
          layer.putImageData(next, 0, 0);
        }
        this.levels.push({ image: layer.canvas as CanvasImageSource, width, height, read: layer });
      }
    } catch {
      this.failed = true;
    }
    return this.levels[Math.min(level, this.levels.length - 1)]!.image;
  }
}
