import { useState } from 'react';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { EditorError } from '../core/types';
import type { Store } from '../store/store';
import type { UiState } from '../store/ui';
import { NumberField } from './NumberField';

export type RepeatCore = Pick<EditorCore, 'bounds' | 'animations' | 'apply' | 'begin' | 'commit' | 'rollback' | 'callTool'>;
export interface RepeatSettings {
  layout: 'ring' | 'grid' | 'line'; count: number; radius: number; rotate: boolean; columns: number;
  /** Space between copies, artboard units. */
  gap: [number, number];
  /** Seconds each copy moves after the one before it. */
  delay: number;
}
export const defaultRepeat: RepeatSettings = { layout: 'ring', count: 8, radius: 80, rotate: true, columns: 4, gap: [12, 12], delay: 0.1 };
const LAYOUTS = [['ring', 'Circle'], ['grid', 'Grid'], ['line', 'Row']] as const;
const none = () => {};

/** The keys `id` itself has in the selected animation, in Animate mode; null without any. */
function keyed(core: RepeatCore, ui: Store<UiState>, id: number) {
  const s = ui.get();
  const animation = s.mode === 'animate' ? core.animations().find((a) => a.id === s.animation) : undefined;
  const times = animation?.properties.filter((p) => p.objectId === id).flatMap((p) => p.keyframes.map((k) => k.time)) ?? [];
  return animation && times.length > 0 ? { animation, last: Math.max(...times) } : null;
}

/** Repeats layer `id` as one undo step and selects every copy. In Animate mode its motion runs through the copies. */
export function repeatLayer(core: RepeatCore, ui: Store<UiState>, id: number, s: RepeatSettings): void {
  const [, , w, h] = core.bounds([id])?.aabb ?? [0, 0, 0, 0];
  const motion = keyed(core, ui, id);
  // The copies are placed by moving the layer; keys in an animation this does not copy would move it back.
  const other = core.animations().find((a) => a.id !== motion?.animation.id && a.properties.some((p) => p.objectId === id && ['x', 'y', 'rotation'].includes(p.key)));
  if (other) throw new EditorError('badQuery', `This layer moves in “${other.name}”. Group it first, or open that animation in Animate mode, then repeat it.`);
  core.begin();
  try {
    const end = motion ? motion.last + s.delay * (s.count - 1) : 0;
    if (motion && end > motion.animation.duration) core.apply([{ op: 'set', id: motion.animation.id, key: 'duration', value: end }]);
    const out = core.callTool('repeat_node', {
      sourceId: id, count: s.count, layout: s.layout,
      ...(s.layout === 'ring' && { radius: s.radius, rotate: s.rotate }),
      ...(s.layout === 'grid' && { columns: s.columns, spacing: [w + s.gap[0], h + s.gap[1]] }),
      ...(s.layout === 'line' && { spacing: [w + s.gap[0], 0] }),
      ...(motion && { animationId: motion.animation.id, delay: s.delay }),
    });
    core.commit();
    if (out.kind === 'json') ui.set({ selection: (out.value as { ids: number[] }).ids });
  } catch (e) {
    core.rollback();
    throw e;
  }
}

/** Repeat in a circle, a grid or a row; shown for one selected layer. */
export function RepeatPanel({ core, ui, selection, edit }: { core: RepeatCore; ui: Store<UiState>; selection: number[]; revision: number; edit: Edit }) {
  const [s, setS] = useState(defaultRepeat);
  if (selection.length !== 1) return null;
  const set = <K extends keyof RepeatSettings>(key: K) => (value: RepeatSettings[K]) => setS((old) => ({ ...old, [key]: value }));
  return (
    <details className="section repeat-panel">
      <summary>Repeat</summary>
      <div role="group" aria-label="Repeat layout" className="repeat-layouts">
        {LAYOUTS.map(([layout, label]) => (
          <button key={layout} type="button" aria-pressed={s.layout === layout} onClick={() => set('layout')(layout)}>{label}</button>
        ))}
      </div>
      <div className="motion-settings">
        <NumberField label="Copies" value={s.count} min={2} max={33} step={0.1} onCancel={none} onChange={(v) => set('count')(Math.round(v))} />
        {s.layout === 'ring' && <NumberField label="Radius" ariaLabel="Repeat radius" value={s.radius} min={1} max={10000} onCancel={none} onChange={set('radius')} />}
        {s.layout === 'grid' && <NumberField label="Columns" value={s.columns} min={1} max={33} step={0.1} onCancel={none} onChange={(v) => set('columns')(Math.round(v))} />}
        {s.layout !== 'ring' && <NumberField label="Gap X" value={s.gap[0]} min={-10000} max={10000} onCancel={none} onChange={(v) => set('gap')([v, s.gap[1]])} />}
        {s.layout === 'grid' && <NumberField label="Gap Y" value={s.gap[1]} min={-10000} max={10000} onCancel={none} onChange={(v) => set('gap')([s.gap[0], v])} />}
        {keyed(core, ui, selection[0]) && <NumberField label="Delay" ariaLabel="Delay between copies" value={s.delay} min={0} max={5} step={0.01} suffix="s" onCancel={none} onChange={set('delay')} />}
      </div>
      {s.layout === 'ring' && (
        <label className="repeat-turn"><input type="checkbox" checked={s.rotate} onChange={(e) => set('rotate')(e.currentTarget.checked)} /> Turn copies outward</label>
      )}
      <button type="button" className="repeat-run" onClick={() => edit(() => repeatLayer(core, ui, selection[0], s))}>Repeat {s.count}×</button>
    </details>
  );
}
