import { useMemo, useState } from 'react';
import type { Edit } from '../app/edit';
import { topmost } from '../app/selection';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { applyMotion, misfit, MOTIONS, type MotionCore, type MotionSettings } from './motion-presets';
import { NumberField } from './NumberField';

const GROUPS = [...new Set(MOTIONS.map((m) => m.group))];
const none = () => {};

/** Ready-made motions for the selected layers: one press adds the keys at the playhead and plays them. */
export function MotionPanel({ core, ui, selection, revision, edit }: {
  core: MotionCore; ui: Store<UiState>; selection: number[]; revision: number; edit: Edit;
}) {
  const [settings, setSettings] = useState<MotionSettings>({ duration: null, strength: 1, stagger: 0.08 });
  const reasons = useMemo(() => {
    void revision; // the document may have gained a stroke or keys
    const ids = topmost(core.tree(), selection);
    return new Map(MOTIONS.map((m) => [m.id, misfit(core, ui, ids, m)]));
  }, [core, ui, selection, revision]);
  if (selection.length === 0) return null;
  const set = (key: keyof MotionSettings) => (value: number) => setSettings((s) => ({ ...s, [key]: value }));
  return (
    <section className="section motion-panel" aria-label="Motion">
      <div className="section-head">
        <span>Motion</span>
        {settings.duration !== null && (
          <button type="button" onClick={() => setSettings((s) => ({ ...s, duration: null }))}>Default time</button>
        )}
      </div>
      {GROUPS.map((group) => (
        <div key={group} role="group" aria-label={group} className="motion-group">
          <span>{group}</span>
          <div>
            {MOTIONS.filter((m) => m.group === group).map((m) => {
              const reason = reasons.get(m.id) ?? null;
              return (
                <button key={m.id} type="button" disabled={reason !== null} title={reason ?? m.hint ?? `${m.label}, ${settings.duration ?? m.duration} s`}
                  onClick={() => edit(() => applyMotion(core, ui, selection, m, settings))}>{m.label}</button>
              );
            })}
          </div>
        </div>
      ))}
      <div className="motion-settings">
        <NumberField label="Time" ariaLabel="Motion time" value={settings.duration} min={0.05} max={60} step={0.05} suffix="s" onCancel={none} onChange={set('duration')} />
        <NumberField label="Strength" ariaLabel="Motion strength" value={settings.strength} min={0.1} max={3} step={0.05} onCancel={none} onChange={set('strength')} />
        {selection.length > 1 && (
          <NumberField label="Stagger" ariaLabel="Motion stagger" value={settings.stagger} min={0} max={5} step={0.01} suffix="s" onCancel={none} onChange={set('stagger')} />
        )}
      </div>
    </section>
  );
}
