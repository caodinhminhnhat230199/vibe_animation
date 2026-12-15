import robotoInline from '../assets/Roboto-Regular.ttf?inline';

function extractDataBase64(src: string): string | null {
  if (!src.startsWith('data:')) return null;
  const idx = src.indexOf(';base64,');
  return idx >= 0 ? src.slice(idx + 8) : null;
}

/** Encodes raw bytes to base64 in chunks so large fonts never blow the call stack. */
export function bytesToBase64(bytes: Uint8Array): string {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, Math.min(i + chunk, bytes.length)));
  }
  return btoa(bin);
}

export class DefaultFontLoader {
  #cached: string | null;
  #pending: Promise<string | null> | null = null;
  #lastError: string | null = null;

  constructor(private readonly src: string, private readonly fetcher: typeof fetch | undefined = globalThis.fetch) {
    this.#cached = extractDataBase64(src);
  }

  /** Preloads the font URL in dev mode; never rejects loudly (errors are captured for read()). */
  preload(): Promise<string | null> | null {
    if (this.#cached !== null) return null;
    if (this.#pending) return this.#pending;
    if (typeof this.fetcher !== 'function') return null;
    this.#lastError = null;
    this.#pending = this.fetcher(this.src)
      .then(async (res) => {
        if (!res.ok) throw new Error(`Failed to load default font (${res.status})`);
        const b64 = bytesToBase64(new Uint8Array(await res.arrayBuffer()));
        this.#cached = b64;
        return b64;
      })
      .catch((err: unknown) => {
        this.#lastError = err instanceof Error ? err.message : String(err);
        return null;
      })
      .finally(() => {
        this.#pending = null;
      });
    return this.#pending;
  }

  read(): string {
    if (this.#cached !== null) return this.#cached;
    const err = this.#lastError;
    void this.preload();
    if (err !== null) throw new Error(err);
    throw new Error('Default font is still loading; try again in a moment');
  }
}

const sharedLoader = new DefaultFontLoader(robotoInline);

/** Preloads Roboto-Regular.ttf in dev mode when `?inline` resolves to a URL instead of a data URI. */
export const preloadDefaultFont = (): Promise<string | null> | null => sharedLoader.preload();

/** Returns base64 bytes for the bundled default Roboto font. */
export const defaultRobotoBase64 = (): string => sharedLoader.read();
