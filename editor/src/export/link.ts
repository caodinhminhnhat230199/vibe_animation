import { encodePayload, type Payload } from '../viewer/payload';

/** Longer links get cut by chat apps and refused by some browsers. */
export const MAX_LINK_CHARS = 30_000;

/** A link to `view.html` next to the editor, with the whole document after `#` (which browsers never send to a server). */
export async function previewLink(payload: Payload, base: string): Promise<string> {
  const url = new URL('view.html', base);
  url.hash = await encodePayload(payload);
  if (url.href.length > MAX_LINK_CHARS)
    throw new Error('This animation is too big for a link (text and images take the most room). Export a video or a GIF instead.');
  return url.href;
}
