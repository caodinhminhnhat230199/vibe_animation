import robotoInline from '../assets/Roboto-Regular.ttf?inline';

let cachedRobotoBase64: string | null = extractDataBase64(robotoInline);
let loadingRoboto: Promise<string> | null = null;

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

/** Preloads Roboto-Regular.ttf in dev mode when `?inline` resolves to a URL instead of a data URI. */
export function preloadDefaultFont(): Promise<string> | null {
  if (cachedRobotoBase64 !== null) return null;
  if (loadingRoboto) return loadingRoboto;
  if (typeof fetch !== 'function') return null;
  loadingRoboto = fetch(robotoInline)
    .then(async (res) => {
      if (!res.ok) throw new Error(`Failed to load default font (${res.status})`);
      const b64 = bytesToBase64(new Uint8Array(await res.arrayBuffer()));
      cachedRobotoBase64 = b64;
      return b64;
    })
    .finally(() => {
      loadingRoboto = null;
    });
  return loadingRoboto;
}

/** Returns base64 bytes for the bundled default Roboto font. */
export function defaultRobotoBase64(): string {
  if (cachedRobotoBase64 !== null) return cachedRobotoBase64;
  void preloadDefaultFont();
  throw new Error('Default font is still loading; try again in a moment');
}
