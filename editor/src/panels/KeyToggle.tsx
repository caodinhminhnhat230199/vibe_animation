import type { ReactNode } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { keyState, toggleKey, type KeyContext, type KeyState } from './keys';

/** A field's ◆ (Call 12): filled when every target has a key at the playhead. */
export function KeyToggle({ state, label, onToggle }: { state: KeyState; label: string; onToggle(): void }) {
  return (
    <button type="button" aria-label={`Keyframe ${label}`} aria-pressed={state === 'key'} className={`key-toggle key-${state}`} onClick={onToggle}>
      ◆
    </button>
  );
}

/** What a panel needs to show ◆ toggles: null in Design mode. */
export interface Keying { keys: KeyContext; core: Pick<EditorCore, 'props' | 'apply'>; edit: Edit }

/** The ◆ of `key` on `ids` (`label`: its aria name, default the key), or nothing without `k`. */
export function diamond(k: Keying | null, ids: number[], key: string, label = key): ReactNode {
  if (!k) return null;
  // The value is read at click time, at the pose (props are posed): the key holds what the designer sees.
  const value = (id: number) => {
    const v = k.core.props([id])[key]?.value;
    return typeof v === 'number' || typeof v === 'string' ? v : null;
  };
  const onToggle = () => k.edit(() => k.core.apply(toggleKey(k.keys, ids, key, value)));
  return <KeyToggle state={keyState(k.keys, ids, key)} label={label} onToggle={onToggle} />;
}

/** `children` with its ◆ beside it, or `children` alone (Design mode keeps its layout). */
export const Keyed = ({ toggle, children }: { toggle: ReactNode; children: ReactNode }) =>
  toggle ? <div className="keyed">{children}{toggle}</div> : <>{children}</>;
