import type { AnimationInfo, Command } from '../core/types';
import { keysAt, SAME_TIME } from './timeline-model';

/** A field's ◆ (Call 12): `key` every target has a key at the playhead, `animated` some target is keyed, else `none`. */
export type KeyState = 'none' | 'animated' | 'key';
/** The selected animation and the playhead, in Animate mode. */
export interface KeyContext { animation: AnimationInfo; time: number }

/** The keyed properties of `key` on each of `ids` in the animation. */
const keyed = (k: KeyContext, ids: number[], key: string) =>
  ids.map((id) => k.animation.properties.find((p) => p.objectId === id && p.key === key));

export function keyState(k: KeyContext, ids: number[], key: string): KeyState {
  const props = keyed(k, ids, key);
  if (ids.length > 0 && props.every((p) => p?.keyframes.some((f) => Math.abs(f.time - k.time) <= SAME_TIME))) return 'key';
  return props.some((p) => p && p.keyframes.length > 0) ? 'animated' : 'none';
}

/**
 * The commands of a ◆ click: in state `key` delete those keys, else key every target at the playhead with its
 * current (posed) `value`; a target without one is skipped.
 */
export function toggleKey(k: KeyContext, ids: number[], key: string, value: (id: number) => number | string | null): Command[] {
  if (keyState(k, ids, key) === 'key') return [{ op: 'deleteKeyframe', ids: keysAt(k.animation, ids, key, k.time) }];
  const animationId = k.animation.id;
  return ids.flatMap((id): Command[] => {
    const v = value(id);
    return v === null ? [] : [{ op: 'setKeyframe', animationId, id, key, time: k.time, value: v }];
  });
}
