import { FPS, snap } from '../app/animate';
import type { AnimationInfo, EventInfo } from '../core/types';

/** Track padding at both ends, px: frame 0 and the last frame stay grabbable. */
export const PAD = 8;

/** Minor tick steps in frames; the first at least 8 px apart is used (Call 10). */
const STEPS = [1, 2, 5, 10, 15, 30, 60];

/** The x of time `t` on a track of `scale` px/s. */
export const xOf = (t: number, scale: number): number => PAD + t * scale;

/** The frame-snapped time at `x`, within [0, duration]. */
export const timeOf = (x: number, scale: number, duration: number): number =>
  Math.min(duration, Math.max(0, snap((x - PAD) / scale)));

/** Ruler ticks: every `step` frames up to the duration, majors every 60 frames (one second). */
export function ticks(duration: number, scale: number): { frame: number; major: boolean }[] {
  if (!(duration > 0 && scale > 0)) return [];
  // ponytail: past 60 frames the step grows in whole seconds; labels may crowd on hour-long animations.
  const step = STEPS.find((f) => (f / FPS) * scale >= 8) ?? FPS * Math.ceil(8 / scale);
  const last = Math.floor(duration * FPS + 1e-6);
  const out = [];
  for (let frame = 0; frame <= last; frame += step) out.push({ frame, major: frame % FPS === 0 });
  return out;
}

/** Label every Nth major tick (second) so labels about 28 px wide do not overlap at `scale` px/s. */
export const labelEvery = (scale: number): number => Math.max(1, Math.ceil(28 / scale));

/** Row label column width and row height, px (theme.css `.row-label`, `.row`). */
export const LABEL_W = 96;
export const ROW_H = 24;

/** Times within this are one key (Call 6). */
export const SAME_TIME = 1e-4;

export interface Row { id: number; label: string; kind?: 'event'; keys: { id: number; time: number }[] }

export function eventRow(anim: AnimationInfo, events: EventInfo[]): Row | null {
  if (events.length === 0) return null;
  return {
    id: -1,
    label: 'Events',
    kind: 'event',
    keys: anim.events.map(({ id, time }) => ({ id, time })),
  };
}

/**
 * One row per KeyedProperty whose node is in `nodes` (every row when `nodes` is empty). A node's own property is
 * labelled by its key, any other object's as `<objectType> <key>` (e.g. `Rect width`); labels that would repeat get
 * the object id (`TrimPath end #12`).
 */
export function rows(anim: AnimationInfo, nodes: ReadonlySet<number>): Row[] {
  const shown = anim.properties.filter((p) => nodes.size === 0 || (p.nodeId !== null && nodes.has(p.nodeId)));
  const label = (p: (typeof shown)[number]) => (p.objectId === p.nodeId ? p.key : `${p.objectType} ${p.key}`);
  const repeats = (l: string) => shown.filter((p) => label(p) === l).length > 1;
  return shown.map((p) => ({
    id: p.id,
    label: repeats(label(p)) ? `${label(p)} #${p.objectId}` : label(p),
    keys: p.keyframes.map(({ id, time }) => ({ id, time })),
  }));
}

/** The delta that moves a key at `grabbed` by about `raw` seconds onto a frame. */
export const snapDelta = (grabbed: number, raw: number): number => snap(grabbed + raw) - grabbed;

/** The keyframe ids of `key` on the objects `ids` at `time`. */
export const keysAt = (anim: AnimationInfo, ids: number[], key: string, time: number): number[] =>
  anim.properties
    .filter((p) => p.key === key && ids.includes(p.objectId))
    .flatMap((p) => p.keyframes.filter((k) => Math.abs(k.time - time) <= SAME_TIME).map((k) => k.id));

/**
 * The keys whose ◆ centre lies in `box` (track coordinates: x from the track's left, y from the first row's top).
 * Keys past `duration` sit at its end, where they are drawn.
 */
export function keysIn(list: Row[], scale: number, duration: number, box: { x0: number; y0: number; x1: number; y1: number }): number[] {
  const [left, right] = [Math.min(box.x0, box.x1), Math.max(box.x0, box.x1)];
  const [top, bottom] = [Math.min(box.y0, box.y1), Math.max(box.y0, box.y1)];
  return list.flatMap((row, i) => {
    const y = (i + 0.5) * ROW_H;
    if (y < top || y > bottom) return [];
    return row.keys.filter((k) => {
      const x = xOf(Math.min(k.time, duration), scale);
      return x >= left && x <= right;
    }).map((k) => k.id);
  });
}
