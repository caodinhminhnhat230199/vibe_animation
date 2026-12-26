import { useState } from 'react';
import type { Edit } from '../app/edit';
import { MAX_MOTIONS, myMotions, saveMotions } from '../core/my-motions';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { fmt } from './design';
import { applyMyMotion, saveMotion, type MotionCore } from './motion-presets';

/** The motions the user saved in this browser: one press adds one, `Save` keeps the selected layer's own. */
export function MyMotions({ core, ui, selection, edit, settings }: {
  core: MotionCore; ui: Store<UiState>; selection: number[]; edit: Edit; settings: { duration: number | null; strength: number; stagger: number };
}) {
  const list = useStore(myMotions, (s) => s.list);
  const animation = useStore(ui, (s) => s.animation);
  const [name, setName] = useState<string | null>(null); // the name being typed
  const [removing, setRemoving] = useState(false);
  const id = selection.length === 1 ? selection[0] : undefined;
  const moves = id !== undefined && core.animations().some((a) => a.id === animation && a.properties.some((p) => p.objectId === id));
  const full = list.length >= MAX_MOTIONS;
  return (
    <div role="group" aria-label="My motions" className="motion-group">
      <span>My motions</span>
      <div>
        {list.map((m) => (
          <button key={m.id} type="button" title={removing ? `Delete ${m.name}` : `${m.name}, ${fmt(m.duration)} s`} aria-label={removing ? `Delete ${m.name}` : m.name}
            onClick={() => (removing ? saveMotions(list.filter((x) => x !== m)) : edit(() => applyMyMotion(core, ui, selection, m, settings)))}>
            {removing ? `× ${m.name}` : m.name}
          </button>
        ))}
        {name === null ? (
          <button type="button" disabled={!moves || full}
            title={full ? `At most ${MAX_MOTIONS} saved motions` : moves ? 'Keep this layer’s position, turn, size and opacity keys for other layers' : 'Select one animated layer first'}
            onClick={() => setName('')}>+ Save</button>
        ) : (
          <form className="motion-save" onSubmit={(e) => {
            e.preventDefault();
            if (id !== undefined) edit(() => saveMotion(core, ui, id, name));
            setName(null);
          }}>
            <input autoFocus aria-label="Motion name" placeholder="Name" maxLength={40} value={name} onChange={(e) => setName(e.currentTarget.value)}
              onKeyDown={(e) => { if (e.key === 'Escape') setName(null); }} />
            <button type="submit">Save</button>
          </form>
        )}
        {list.length > 0 && <button type="button" aria-pressed={removing} onClick={() => setRemoving(!removing)}>{removing ? 'Done' : 'Delete…'}</button>}
      </div>
    </div>
  );
}
