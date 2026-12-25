import { VbiePlayer } from '@vbie/web';
import { decodePayload } from './payload';

// Runs on its own page: `view.html#…`, with the payload after `#`.
async function show(): Promise<void> {
  const canvas = document.querySelector('canvas')!;
  const message = document.getElementById('message')!;
  try {
    const { bytes, title, artboard, machine } = await decodePayload(location.hash.slice(1));
    if (title) document.title = title;
    const player = await VbiePlayer.create({ canvas, bytes, artboard, stateMachine: machine });
    // Without a state machine a click has nothing to do, so it plays the animation again.
    if (!machine) canvas.addEventListener('click', () => player.reset());
  } catch (e) {
    canvas.hidden = true;
    message.textContent = e instanceof Error ? e.message : String(e);
    message.hidden = false;
  }
}

addEventListener('hashchange', () => location.reload());
void show();
