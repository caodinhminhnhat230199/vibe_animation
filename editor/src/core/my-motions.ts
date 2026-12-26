import { createStore, type Store } from '../store/store';
import { EditorError, type AnimationInfo, type Command, type Interpolation, type LoopMode } from './types';

/** `mode`: how `values` meet the layer: added to its own value, multiplied with it, or as they are. */
interface Track { key: string; mode: 'add' | 'scale' | 'set'; keys: { time: number; value: number; interpolation: Interpolation }[] }
/** A layer's own movement, saved to use on other layers. Times start at 0. */
export interface MyMotion { id: string; name: string; duration: number; loops: boolean; tracks: Track[] }

const MODES = new Map<string, Track['mode']>([['x', 'add'], ['y', 'add'], ['rotation', 'add'], ['scaleX', 'scale'], ['scaleY', 'scale'], ['opacity', 'set']]);
const EASINGS = new Set(['linear', 'hold', 'cubic', 'elastic', 'spring']);
const STORAGE = 'vbie.my-motions';
export const MAX_MOTIONS = 30;
const MAX_KEYS = 600;
const MAX_NAME = 40;
const loopsBack = (loop: LoopMode) => loop !== 'oneShot';

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null;
const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** One saved motion, or null when it is damaged; the core checks the numbers of an easing itself. */
function read(v: unknown): MyMotion | null {
  if (!isObject(v) || typeof v.id !== 'string' || typeof v.name !== 'string' || !finite(v.duration) || v.duration <= 0 || !Array.isArray(v.tracks)) return null;
  const tracks: Track[] = [];
  let count = 0;
  for (const t of v.tracks) {
    const mode = isObject(t) && typeof t.key === 'string' ? MODES.get(t.key) : undefined;
    if (!mode || !Array.isArray(t.keys) || t.keys.length === 0 || (count += t.keys.length) > MAX_KEYS) return null;
    const { duration } = v;
    if (!t.keys.every((k: unknown) => isObject(k) && finite(k.time) && k.time >= 0 && k.time <= duration && finite(k.value)
      && isObject(k.interpolation) && EASINGS.has(String(k.interpolation.type)))) return null;
    tracks.push({ key: t.key, mode, keys: t.keys });
  }
  return tracks.length > 0 ? { id: v.id, name: v.name.slice(0, MAX_NAME), duration: v.duration, loops: v.loops === true, tracks } : null;
}

export function loadMotions(): MyMotion[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(STORAGE) ?? '[]');
    return Array.isArray(v) ? v.map(read).filter((m) => m !== null).slice(0, MAX_MOTIONS) : [];
  } catch {
    return [];
  }
}

/** The motions saved in this browser. */
export const myMotions: Store<{ list: MyMotion[] }> = createStore({ list: loadMotions() });

export function saveMotions(list: MyMotion[]): void {
  myMotions.set({ list: list.slice(0, MAX_MOTIONS) });
  try { localStorage.setItem(STORAGE, JSON.stringify(myMotions.get().list)); } catch { /* kept for this session only */ }
}

/** The movement of layer `id` itself in `animation`, relative to `base`, its values without the animation; null without any. */
export function captureMotion(animation: AnimationInfo | undefined, id: number, base: (key: string) => number, name: string): MyMotion | null {
  const own = animation?.properties.filter((p) => p.objectId === id && MODES.has(p.key) && p.keyframes.length > 0) ?? [];
  const times = own.flatMap((p) => p.keyframes.map((k) => k.time));
  if (!animation || times.length === 0) return null;
  if (times.length > MAX_KEYS) throw new EditorError('badQuery', `A saved motion holds at most ${MAX_KEYS} keys`);
  const start = Math.min(...times);
  const loops = loopsBack(animation.loop);
  const tracks = own.map((p): Track => {
    const from = base(p.key);
    const mode = MODES.get(p.key) === 'scale' && Math.abs(from) < 1e-6 ? 'set' : MODES.get(p.key)!; // nothing to multiply
    return {
      key: p.key, mode, keys: p.keyframes.map((k) => ({
        time: k.time - start, interpolation: k.interpolation,
        value: mode === 'add' ? Number(k.value) - from : mode === 'scale' ? Number(k.value) / from : Number(k.value),
      })),
    };
  });
  // A loop keeps the pause at its end; anything else lasts from its first key to its last.
  const duration = Math.max(loops ? animation.duration - start : 0, Math.max(...times) - start, 0.05);
  return { id: crypto.randomUUID(), name: name.trim().slice(0, MAX_NAME) || 'Motion', duration, loops, tracks };
}

/** The keys of `motion` on layer `id` from `startTime`, stretched by `speed` and made stronger by `strength`. */
export function motionCommands(motion: MyMotion, id: number, at: { animationId: number; startTime: number }, base: (key: string) => number, stretch: number, strength: number): Command[] {
  return motion.tracks.flatMap((t) => {
    const from = base(t.key);
    return t.keys.map((k): Command => ({
      op: 'setKeyframe', animationId: at.animationId, id, key: t.key, time: at.startTime + k.time * stretch, interpolation: k.interpolation,
      value: t.mode === 'add' ? from + k.value * strength : t.mode === 'scale' ? from * (1 + (k.value - 1) * strength) : k.value,
    }));
  });
}
