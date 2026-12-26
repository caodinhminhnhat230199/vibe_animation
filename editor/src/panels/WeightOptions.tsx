import { useSyncExternalStore } from 'react';
import type { EditorCore } from '../core/editor-core';
import { useStore, type Store } from '../store/store';
import { defaultWeights, type UiState, type WeightSettings } from '../store/ui';
import { selectedSkins } from '../tools/weights';
import { NumberField } from './NumberField';

const none = () => {};

/** The bar over the canvas while the weight brush is active. */
export function WeightOptions({ core, ui }: { core: EditorCore; ui: Store<UiState> }) {
  const active = useStore(ui, (s) => s.tool === 'weights' && !s.preview);
  return active ? <Bar core={core} ui={ui} /> : null;
}

function Bar({ core, ui }: { core: EditorCore; ui: Store<UiState> }) {
  const s = useStore(ui, (u) => u.weights ?? defaultWeights);
  const selection = useStore(ui, (u) => u.selection);
  useSyncExternalStore(core.subscribe.bind(core), () => core.docRevision); // the bones follow the document
  const rig = core.rig();
  const used = new Set(selectedSkins(core, selection, rig).flatMap((skin) => skin.boneIds));
  const bones = rig.bones.filter((b) => used.has(b.id));
  const set = (next: Partial<WeightSettings>) => ui.set({ weights: { ...s, ...next } });
  if (bones.length === 0) {
    return <div className="tool-options" role="status">Select a layer that is bound to bones.</div>;
  }
  return (
    <div className="tool-options" role="toolbar" aria-label="Weight brush options">
      <select aria-label="Bone" value={bones.some((b) => b.id === s.boneId) ? s.boneId! : [...used].find((id) => bones.some((b) => b.id === id))} onChange={(e) => {
        set({ boneId: Number(e.currentTarget.value) });
        e.currentTarget.blur(); // keys go back to the canvas
      }}>
        {bones.map((b) => <option key={b.id} value={b.id}>{b.name || `Bone ${b.id}`}</option>)}
      </select>
      <select aria-label="Weight mode" value={s.mode} onChange={(e) => {
        set({ mode: e.currentTarget.value as WeightSettings['mode'] });
        e.currentTarget.blur();
      }}>
        <option value="add">Add</option><option value="subtract">Take away</option><option value="smooth">Even out</option>
      </select>
      <NumberField label="Radius" ariaLabel="Weight brush radius" value={s.radius} min={2} max={1000} onCancel={none} onChange={(radius) => set({ radius })} />
      <NumberField label="Strength" ariaLabel="Weight brush strength" value={Math.round(s.strength * 100)} min={1} max={100} suffix="%" onCancel={none} onChange={(v) => set({ strength: v / 100 })} />
    </div>
  );
}
