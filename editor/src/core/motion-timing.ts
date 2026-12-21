import { formatTrajectories, trackMotion } from './motion-track';

/** A grayscale video sample: `luma` is one byte per pixel, the same size for every sample. */
export interface LumaSample { time: number; luma: Uint8Array }

const MAX_TIMING_CHARS = 2000;

/** Pixel changes at or below this are compression noise. */
const NOISE = 10;
/** An interval moves when its change is above this share of the busiest interval. */
const ACTIVE = 0.12;
const EASINGS: Array<[string, [number, number, number, number]]> = [
  ['linear', [0, 0, 1, 1]],
  ['easeIn', [0.42, 0, 1, 1]],
  ['easeOut', [0, 0, 0.58, 1]],
  ['easeInOut', [0.42, 0, 0.58, 1]],
];

/** y of the cubic bezier timing curve (0,0) (x1,y1) (x2,y2) (1,1) at x. */
function bezier([x1, y1, x2, y2]: [number, number, number, number], x: number): number {
  const at = (a: number, b: number, t: number) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 30; i++) {
    const mid = (lo + hi) / 2;
    if (at(x1, x2, mid) < x) lo = mid; else hi = mid;
  }
  return at(y1, y2, (lo + hi) / 2);
}

const f2 = (v: number) => v.toFixed(2);

/**
 * Motion timing read from frame-to-frame pixel change: when things move, in how many bursts, how progress
 * accumulates over the main burst (change per frame stands in for speed), the closest named easing, and where
 * in the frame the change happens. Text for the agent, or undefined with fewer than 3 samples.
 */
export function motionTiming(samples: LumaSample[], width: number, height: number): string | undefined {
  if (samples.length < 3 || width * height === 0) return undefined;
  const pixels = width * height;
  const energy: number[] = [];
  let [minX, minY, maxX, maxY] = [width, height, -1, -1];
  for (let i = 1; i < samples.length; i++) {
    const [a, b] = [samples[i - 1].luma, samples[i].luma];
    let sum = 0;
    for (let p = 0; p < pixels; p++) {
      const d = Math.abs(a[p] - b[p]);
      if (d <= NOISE) continue;
      sum += d;
      const [x, y] = [p % width, Math.floor(p / width)];
      [minX, minY, maxX, maxY] = [Math.min(minX, x), Math.min(minY, y), Math.max(maxX, x), Math.max(maxY, y)];
    }
    energy.push(sum / pixels);
  }
  const time = (i: number) => samples[i].time;
  const span = `${f2(time(samples.length - 1) - time(0))} s`;
  const peak = Math.max(...energy);
  if (peak < 0.05) return `Video timing (${samples.length} samples over ${span}): no clear motion.`;

  // Bursts: runs of moving intervals; interval i spans samples i..i+1. A single still interval between two
  // moving ones is a repeated frame (a clip below the sampling rate), not a pause.
  const moving = energy.map((e) => e > ACTIVE * peak);
  const active = moving.map((m, i) => m || (i > 0 && moving[i - 1] && moving[i + 1] === true));
  const bursts: Array<{ from: number; to: number; total: number }> = [];
  energy.forEach((e, i) => {
    if (!active[i]) return;
    const last = bursts.at(-1);
    if (last && last.to === i) { last.to = i + 1; last.total += e; } else bursts.push({ from: i, to: i + 1, total: e });
  });
  const main = bursts.reduce((a, b) => (b.total > a.total ? b : a));
  // Cumulative change over the main burst, read at each tenth of its time.
  const [t0, t1] = [time(main.from), time(main.to)];
  const cumulative = [0];
  for (let i = main.from; i < main.to; i++) cumulative.push(cumulative.at(-1)! + energy[i]);
  const progress = Array.from({ length: 11 }, (_, k) => {
    const t = t0 + ((t1 - t0) * k) / 10;
    let i = main.from;
    while (i < main.to - 1 && time(i + 1) < t) i++;
    const u = Math.min(1, Math.max(0, (t - time(i)) / (time(i + 1) - time(i))));
    const c = cumulative[i - main.from] + (cumulative[i - main.from + 1] - cumulative[i - main.from]) * u;
    return c / cumulative.at(-1)!;
  });
  const easing = EASINGS.map(([name, curve]) => {
    const error = progress.reduce((s, p, k) => s + (p - bezier(curve, k / 10)) ** 2, 0);
    return { name, error };
  }).reduce((a, b) => (b.error < a.error ? b : a)).name;
  const busiest = energy.indexOf(peak);

  const parts = [
    `Video timing (${samples.length} samples over ${span}): motion ${f2(time(bursts[0].from))}-${f2(time(bursts.at(-1)!.to))} s,`
      + ` fastest around ${f2((time(busiest) + time(busiest + 1)) / 2)} s.`,
    `Main move ${f2(t0)}-${f2(t1)} s (${f2(t1 - t0)} s); its progress at each tenth: ${progress.map(f2).join(', ')}; closest easing ${easing}.`,
  ];
  if (bursts.length > 1) {
    parts.push(`${bursts.length} bursts: ${bursts.map((b) => `${f2(time(b.from))}-${f2(time(b.to))} s (${Math.round((100 * b.total) / main.total)}%)`).join(', ')};`
      + ' small ones after the main move suggest overshoot, bounce or settle.');
  }
  parts.push(`Change happens within x ${f2(minX / width)}-${f2((maxX + 1) / width)}, y ${f2(minY / height)}-${f2((maxY + 1) / height)} of the frame.`);
  const base = parts.join(' ');
  const traj = formatTrajectories(trackMotion(samples, width, height), MAX_TIMING_CHARS - base.length - 1);
  return (traj ? `${base} ${traj}` : base).slice(0, MAX_TIMING_CHARS);
}
