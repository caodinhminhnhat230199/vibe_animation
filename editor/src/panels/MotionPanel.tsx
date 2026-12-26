import { useMemo, useState } from 'react';
import type { Edit } from '../app/edit';
import { topmost } from '../app/selection';
import { myStyle, TEMPOS } from '../core/my-style';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { fmt } from './design';
import { applyMotion, misfit, MOTIONS, type Motion, type MotionCore, type MotionSettings } from './motion-presets';
import { MyMotions } from './MyMotions';
import { NumberField } from './NumberField';

const GROUPS = [...new Set(MOTIONS.map((m) => m.group))];
const none = () => {};

/** Ready-made motions for the selected layers: one press adds the keys at the playhead and plays them. */
export function MotionPanel({ core, ui, selection, revision, edit }: {
  core: MotionCore; ui: Store<UiState>; selection: number[]; revision: number; edit: Edit;
}) {
  const tempo = useStore(myStyle, (s) => s.tempo);
  const animation = useStore(ui, (s) => s.animation);
  const { time, strength } = tempo ? TEMPOS[tempo] : { time: 1, strength: 1 };
  const [settings, setSettings] = useState<Record<'duration' | 'strength', number | null> & { stagger: number }>({ duration: null, strength: null, stagger: 0.08 });
  const settingsFor = (m: Motion): MotionSettings =>
    ({ ...settings, duration: settings.duration ?? m.duration * time, strength: settings.strength ?? strength });
  const reasons = useMemo(() => {
    void [revision, animation]; // the document may have gained a stroke or keys, or another animation is selected
    const ids = topmost(core.tree(), selection);
    return new Map(MOTIONS.map((m) => [m.id, misfit(core, ui, ids, m)]));
  }, [core, ui, selection, revision, animation]);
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
                <button key={m.id} type="button" disabled={reason !== null} title={reason ?? m.hint ?? `${m.label}, ${fmt(settingsFor(m).duration)} s`}
                  onClick={() => edit(() => applyMotion(core, ui, selection, m, settingsFor(m)))}>{m.label}</button>
              );
            })}
          </div>
        </div>
      ))}
      <MyMotions core={core} ui={ui} selection={selection} edit={edit} settings={{ ...settings, strength: settings.strength ?? 1 }} />
      <div className="motion-settings">
        <NumberField label="Time" ariaLabel="Motion time" value={settings.duration} min={0.05} max={60} step={0.05} suffix="s" onCancel={none} onChange={set('duration')} />
        <NumberField label="Strength" ariaLabel="Motion strength" value={settings.strength ?? strength} min={0.1} max={3} step={0.05} onCancel={none} onChange={set('strength')} />
        {selection.length > 1 && (
          <NumberField label="Stagger" ariaLabel="Motion stagger" value={settings.stagger} min={0} max={5} step={0.01} suffix="s" onCancel={none} onChange={set('stagger')} />
        )}
      </div>
    </section>
  );
}
