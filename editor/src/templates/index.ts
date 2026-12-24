import { defaultRobotoBase64, preloadDefaultFont } from '../core/default-font';

export interface Template {
  id: string;
  title: string;
  /** What a viewer can do with it, or what it shows. */
  about: string;
  group: 'Controls' | 'Loading' | 'Feedback' | 'Characters' | 'Stories';
  /** Seconds into the preview for the still picture. */
  poster: number;
  /** Length of one preview pass. */
  seconds: number;
  /** Presses the preview makes: `[time, x, y]` in artboard units. */
  taps?: [number, number, number][];
}

export const TEMPLATES: Template[] = [
  { id: 'pay-button', title: 'Pay button', about: 'Tap: pays, then confirms', group: 'Controls', poster: 0, seconds: 3.6, taps: [[0.5, 160, 80]] },
  { id: 'like-button', title: 'Like button', about: 'Tap to like and unlike', group: 'Controls', poster: 0.75, seconds: 2.4, taps: [[0.5, 120, 120]] },
  { id: 'day-night', title: 'Day and night switch', about: 'Tap to switch', group: 'Controls', poster: 0, seconds: 3, taps: [[0.4, 96, 90], [1.8, 184, 90]] },
  { id: 'download', title: 'Download', about: 'Tap: progress, then done', group: 'Controls', poster: 1.8, seconds: 4, taps: [[0.4, 120, 120]] },
  { id: 'spinner', title: 'Spinner', about: 'Loops', group: 'Loading', poster: 0.5, seconds: 3.2 },
  { id: 'bouncing-dots', title: 'Bouncing dots', about: 'Loops', group: 'Loading', poster: 0.42, seconds: 3.6 },
  { id: 'skeleton', title: 'Skeleton', about: 'Loops', group: 'Loading', poster: 0.5, seconds: 3 },
  { id: 'progress-count', title: 'Goal progress', about: 'Counts to the percent your app sets', group: 'Loading', poster: 1.6, seconds: 2.6 },
  { id: 'success', title: 'Success', about: 'Plays once', group: 'Feedback', poster: 0.85, seconds: 2.6 },
  { id: 'failure', title: 'Failure', about: 'Plays once', group: 'Feedback', poster: 1.2, seconds: 2.2 },
  { id: 'empty-state', title: 'Nothing here yet', about: 'Loops', group: 'Feedback', poster: 0.9, seconds: 4 },
  { id: 'bell', title: 'Notification bell', about: 'Tap to ring', group: 'Feedback', poster: 0.62, seconds: 3.4, taps: [[1.8, 120, 110]] },
  { id: 'gift-box', title: 'Gift box', about: 'Tap to open, shows the points your app sets', group: 'Feedback', poster: 1.5, seconds: 3.2, taps: [[0.6, 180, 250]] },
  { id: 'level-badge', title: 'Level up', about: 'Plays once, rays keep turning', group: 'Feedback', poster: 1.1, seconds: 3 },
  { id: 'countdown', title: 'Countdown', about: 'Plays once', group: 'Feedback', poster: 0.45, seconds: 4.4 },
  { id: 'cat', title: 'Cat', about: 'Tap to pet', group: 'Characters', poster: 0.5, seconds: 4, taps: [[1.8, 180, 230]] },
  { id: 'robot', title: 'Robot', about: 'Hover or tap: it waves', group: 'Characters', poster: 1.1, seconds: 3.6, taps: [[0.6, 180, 250]] },
  { id: 'pixel-slime', title: 'Pixel slime', about: 'Loops, drawn pixel by pixel', group: 'Characters', poster: 0.5, seconds: 3 },
  { id: 'year-recap', title: 'Year in review', about: 'Three pages to tap through, on each user\'s own numbers', group: 'Stories', poster: 4.6, seconds: 6, taps: [[2.4, 180, 588]] },
];

const files = import.meta.glob<string>('./*.vbie.json', { query: '?raw', import: 'default' });

/** The template's document, with the bundled font put in. */
export async function loadTemplate(id: string): Promise<Uint8Array> {
  let text: string;
  if (id === 'year-recap') text = (await import('../../../fixtures/year-recap.vbie.json?raw')).default;
  else {
    const file = files[`./${id}.vbie.json`];
    if (!file) throw new Error(`No template ${id}`);
    text = await file();
  }
  if (text.includes('"$roboto"')) {
    await preloadDefaultFont();
    text = text.replace('"$roboto"', () => JSON.stringify(defaultRobotoBase64()));
  }
  return new TextEncoder().encode(text);
}
