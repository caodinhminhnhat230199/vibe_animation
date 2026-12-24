import { VbiePlayer, type VbieViewModel } from '@vbie/web';

/** One user's year, as an app's backend would send it. Money is in đồng. */
export interface Recap {
  name: string;
  year: number;
  transactions: number;
  saved: number;
  busiestDay: string;
  savingRank: number;
  coffee: number;
  ride: number;
  shopping: number;
  cups: number;
  coffeeDay: string;
  nightPercent: number;
}

export const SAMPLE: Recap = {
  name: 'Minh', year: 2026, transactions: 1284, saved: 18_300_000, busiestDay: '11 tháng 11', savingRank: 5,
  coffee: 14_200_000, ride: 8_600_000, shopping: 5_100_000, cups: 312, coffeeDay: 'thứ Hai', nightPercent: 68,
};

const million = (v: number) => v / 1e6;

/** The story's view model for `r`: what the file shows, worked out from what the backend knows. */
export function recapValues(r: Recap): Record<string, string | number> {
  const spent = [r.coffee, r.ride, r.shopping];
  const most = Math.max(...spent);
  // Bubble areas follow the money, down to a size whose label can still be read.
  const [coffeeSize, rideSize, shoppingSize] = spent.map((v) => (most > 0 ? Math.max(0.6, 1.2 * Math.sqrt(v / most)) : 1));
  const stackMeters = Math.round(r.cups * 0.12); // a 12 cm cup
  return {
    name: r.name, year: r.year, transactions: r.transactions, savingRank: r.savingRank, busiestDay: r.busiestDay,
    spentMillion: million(spent.reduce((a, b) => a + b, 0)), savedMillion: million(r.saved),
    topCategory: ['cà phê', 'di chuyển', 'mua sắm'][spent.indexOf(most)],
    coffeeMillion: million(r.coffee), rideMillion: million(r.ride), shoppingMillion: million(r.shopping),
    coffeeSize, rideSize, shoppingSize,
    cups: r.cups, stackMeters, stackFloors: Math.max(1, Math.round(stackMeters / 3)),
    liters: Math.round(r.cups * 0.25), bottles: Math.max(1, Math.round((r.cups * 0.25) / 19)),
    coffeeDay: r.coffeeDay, nightPercent: r.nightPercent,
  };
}

export function applyRecap(model: Pick<VbieViewModel, 'setNumber' | 'setString'>, r: Recap): void {
  for (const [name, value] of Object.entries(recapValues(r))) {
    if (typeof value === 'number') model.setNumber(name, value);
    else model.setString(name, value);
  }
}

/** The share card, its own artboard in the same file, as a story-sized PNG. */
export async function shareCard(src: string, r: Recap): Promise<Blob> {
  const player = await VbiePlayer.create({ canvas: document.createElement('canvas'), src, artboard: 'ShareCard' });
  try {
    applyRecap(player.viewModel(), r);
    return await player.toBlob(1080, 1920);
  } finally {
    player.destroy();
  }
}

/** Opens the system share sheet with the card, or saves it where that is not available. */
export async function share(card: Blob): Promise<void> {
  const file = new File([card], 'nhin-lai-nam.png', { type: 'image/png' });
  if (navigator.canShare?.({ files: [file] })) {
    try {
      return await navigator.share({ files: [file] });
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return; // the user closed the sheet
      // Without a recent tap the browser refuses to open the sheet: save the file instead.
    }
  }
  const a = document.createElement('a');
  a.href = URL.createObjectURL(file);
  a.download = file.name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
