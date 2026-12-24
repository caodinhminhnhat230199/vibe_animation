/** A document to show on its own: in a web page file or in the part of a link after `#`. */
export interface Payload { bytes: Uint8Array; title: string; artboard?: string; machine?: string }

/** A payload that unpacks to more than this is refused: a link can come from anyone. */
export const MAX_PAYLOAD_BYTES = 64 * 1024 * 1024;

async function through(bytes: Uint8Array, stream: CompressionStream | DecompressionStream, max = Infinity): Promise<Uint8Array> {
  const reader = new Blob([bytes as Uint8Array<ArrayBuffer>]).stream().pipeThrough(stream).getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > max) {
      await reader.cancel();
      throw new Error('This animation is too large to open');
    }
    chunks.push(value);
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.length;
  }
  return out;
}

function toBase64Url(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

const fromBase64Url = (s: string) =>
  Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));

export async function encodePayload({ bytes, title, artboard, machine }: Payload): Promise<string> {
  const q = new URLSearchParams({ t: title });
  if (artboard) q.set('a', artboard);
  if (machine) q.set('m', machine);
  q.set('d', toBase64Url(await through(bytes, new CompressionStream('deflate-raw'))));
  return q.toString();
}

export async function decodePayload(text: string): Promise<Payload> {
  const q = new URLSearchParams(text);
  const data = q.get('d');
  if (!data) throw new Error('This link has no animation in it');
  let bytes: Uint8Array;
  try {
    bytes = await through(fromBase64Url(data), new DecompressionStream('deflate-raw'), MAX_PAYLOAD_BYTES);
  } catch (e) {
    if (e instanceof Error && e.message.includes('too large')) throw e;
    throw new Error('This link is damaged or was cut short');
  }
  return { bytes, title: q.get('t') ?? '', artboard: q.get('a') ?? undefined, machine: q.get('m') ?? undefined };
}
