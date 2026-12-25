import page from '../../view.html?raw';
import { encodePayload, type Payload } from '../viewer/payload';

/** Longer links get cut by chat apps and refused by some browsers. */
export const MAX_LINK_CHARS = 30_000;

const escapeHtml = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);

/**
 * One HTML file with the player and the document inside: any browser plays it, offline too. File previews (chat apps,
 * mail, Files on a phone) run no scripts, so there it shows `still`, a picture as a data URL, and says what to do.
 */
export async function webPage(payload: Payload, still: string): Promise<Blob> {
  const { default: player } = await import('virtual:vbie-viewer');
  const doc = await encodePayload(payload); // URL encoded: no character that HTML treats as markup but `&`
  const html = page
    .replace(/<title>.*<\/title>/, () => `<title>${escapeHtml(payload.title)}</title>`)
    .replace('<canvas></canvas>', () => `<canvas></canvas>
    <div id="still">
      <img src="${still}" alt="${escapeHtml(payload.title)}" />
      <p>This preview only shows a picture. To play it, open the file in an up-to-date browser on a computer.</p>
    </div>`)
    .replace(/<script type="module".*<\/script>/, () =>
      `<script type="text/plain" id="vbie-doc">${doc}</script>\n    <script>${player.replace(/<\/script/gi, '<\\/script')}</script>`);
  return new Blob([html], { type: 'text/html' });
}

/** A link to `view.html` next to the editor, with the whole document after `#` (which browsers never send to a server). */
export async function previewLink(payload: Payload, base: string): Promise<string> {
  const url = new URL('view.html', base);
  url.hash = await encodePayload(payload);
  if (url.href.length > MAX_LINK_CHARS)
    throw new Error('This animation is too big for a link (text and images take the most room). Export a web page file instead.');
  return url.href;
}
