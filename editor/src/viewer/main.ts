import { VbiePlayer } from '@vbie/web';
import { decodePayload } from './payload';

// Runs on its own page: `view.html#…` for a link, or a web page file that carries the payload in `#vbie-doc`.
async function show(): Promise<void> {
  const canvas = document.querySelector('canvas')!;
  const message = document.getElementById('message')!;
  // The picture of a web page file stays until the first frame; what it says is only for where no script runs.
  const still = document.getElementById('still');
  still?.querySelector('p')?.remove();
  try {
    const embedded = document.getElementById('vbie-doc')?.textContent;
    const { bytes, title, artboard, machine } = await decodePayload(embedded ?? location.hash.slice(1));
    if (title) document.title = title;
    const player = await VbiePlayer.create({ canvas, bytes, artboard, stateMachine: machine });
    // Without a state machine a click has nothing to do, so it plays the animation again.
    if (!machine) canvas.addEventListener('click', () => player.reset());
    still?.remove();
  } catch (e) {
    still?.remove();
    canvas.hidden = true;
    message.textContent = e instanceof Error ? e.message : String(e);
    message.hidden = false;
  }
}

addEventListener('hashchange', () => location.reload());
void show();
